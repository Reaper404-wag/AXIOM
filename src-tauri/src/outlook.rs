//! Read-only projection. No job creation, account reservations, model prompts
//! or changes to the approval token. Execution always rechecks actual limits.
use super::*;
use subscriptions::capacity::{self, Step};

#[derive(Deserialize)]
#[serde(tag = "scope", rename_all = "lowercase")]
pub enum Target {
    Auto { plan: Box<Plan> },
    Road { id: String },
    Cycle { revision: u64 },
}

fn cursor(e: &Engine, r: &Road) -> Res<(usize, bool)> {
    if r.base.is_empty() {
        return Ok((0, false));
    }
    let Some(row) = progress(e, &r.id)?.pop() else {
        return Ok((0, false));
    };
    let job = e.get(&row.id)?;
    let phase = r.plan.phases.get(row.index).ok_or("Invalid phase")?;
    let prior = r
        .plan
        .phases
        .iter()
        .take(row.index)
        .map(|p| p.steps.lines().filter(|l| !l.trim().is_empty()).count())
        .sum::<usize>();
    let len = mission::waves(&phase.steps, false)?.len();
    let done = passed(&job) || job.applied;
    Ok((
        prior + if done { len } else { row.verified.min(len) },
        done && row.index + 1 == r.plan.phases.len(),
    ))
}

fn plan_steps(
    e: &Engine,
    roads: &[Road],
    keys: &Keys,
    budget: u64,
) -> Res<(Vec<Step>, Vec<Value>, usize)> {
    let mut available = budget;
    let mut steps = vec![];
    let mut stages = vec![];
    let mut verified = 0;
    for (i, r) in roads.iter().enumerate() {
        r.plan.validate()?;
        let (mut skip, finished) = cursor(e, r)?;
        verified += skip;
        if finished {
            continue;
        }
        let batch = i + 1;
        let mut picks = if let Some(team) = &r.plan.team {
            team.check_keys(keys)?;
            rank_steps(e, r, keys, available, skip, true)?
        } else {
            vec![]
        }
        .into_iter();
        let mut names = vec![];
        let before = steps.len();
        let mut api = 0;
        for (k, phase) in r.plan.phases.iter().enumerate() {
            names.push(&phase.title);
            for (n, wave) in mission::waves(&phase.steps, false)?.iter().enumerate() {
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                let (model, price, expected) = if r.plan.team.is_some() {
                    let (index, pick) = picks.next().ok_or("Incomplete forecast")?;
                    if index != k {
                        return Err("Invalid step order".into());
                    }
                    {
                        let expected = pick.expected_cost();
                        (pick.model, pick.price, expected)
                    }
                } else {
                    ("Codex".into(), 0, 0)
                };
                available = available.saturating_sub(price);
                api += price;
                steps.push(Step {
                    batch,
                    phase: k + 1,
                    step: n + 1,
                    kind: capacity::kind(&wave[0]),
                    model,
                    api: price,
                    expected,
                });
            }
        }
        if r.plan.design.is_some() {
            steps.push(Step {
                batch,
                phase: r.plan.phases.len(),
                step: 0,
                kind: "read",
                model: "Codex".into(),
                api: 0,
                expected: 0,
            });
        }
        if steps.len() > before {
            stages.push(json!({"batch":batch,"titles":names,"count":steps.len()-before,"api":api}));
        }
    }
    Ok((steps, stages, verified))
}

pub(super) async fn calculate(
    e: &Engine,
    path: &str,
    target: Target,
    keys: &Keys,
    budget: u64,
) -> Res<Value> {
    e.memory(path)?;
    if budget > 1_000_000_000 {
        return Err("Invalid API cap".into());
    }
    let (roads, cap) = match target {
        Target::Auto { plan } => {
            plan.validate()?;
            let cap = plan.team.as_ref().map_or(0, |t| t.cap);
            (
                vec![Road {
                    plan: *plan,
                    id: "preview".into(),
                    project: path.into(),
                    base: String::new(),
                    policy: String::new(),
                    deadline: 0,
                    fix_tests: false,
                    batch: None,
                }],
                cap,
            )
        }
        Target::Road { id } => {
            let r = load(e, &id)?;
            if r.project != path || r.batch.as_ref().is_some_and(|b| b.retired) {
                return Err("Stale roadmap".into());
            }
            let t = totals(e, &id)?;
            let cap = r
                .plan
                .team
                .as_ref()
                .map_or(0, |t| t.cap)
                .saturating_sub(t.spent.saturating_add(t.held));
            (vec![r], cap)
        }
        Target::Cycle { revision } => cycle::remaining_roads(e, path, revision)?,
    };
    let reserve = roads
        .first()
        .ok_or("Нет задач / No pending work")?
        .plan
        .reserve;
    let available = budget.saturating_sub(advisors::used(e)?).min(cap);
    let (steps, stages, verified) = plan_steps(e, &roads, keys, available)?;
    let api = steps.iter().map(|s| s.api).sum::<u64>();
    let mut report = capacity::project(e, path, reserve, &steps, available).await?;
    report["stages"] = json!(stages);
    report["verified"] = json!(verified);
    report["api"] = json!(api);
    report["expected"] = json!(steps.iter().map(|s| s.expected).sum::<u64>());
    report["available"] = json!(available);
    Ok(report)
}

#[tauri::command]
pub async fn project_forecast(
    state: State<'_, Engine>,
    project: String,
    target: Target,
    keys: Keys,
    budget: u64,
) -> Res<Value> {
    let result = calculate(&state, &project, target, &keys, budget).await;
    state.trace_forecast(&result);
    result
}
