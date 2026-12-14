//! Project-level evaluation. The unit of observation is a roadmap, not a worker,
//! checkpoint or retry. Recompute from the ledger so a rollback or forget takes effect.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Attempt {
    cohort: String,
    hidden: bool,
    stage: String,
    last: bool,
    approved: bool,
    checked: bool,
    format: bool,
    manual: bool,
    audit: bool,
    audited: bool,
    control: bool,
    result: String,
    retry: bool,
    gap: bool,
    replay: bool,
    solo: bool,
    models: Vec<String>,
    lead: String,
    control_failure: bool,
    cost: u64,
    held: u64,
    elapsed: u64,
    tokens: u64,
}

#[derive(Default, Serialize, Debug)]
struct Summary {
    maps: usize,
    accepted: usize,
    first: usize,
    manual: usize,
    format: usize,
    stopped: usize,
    reverted: usize,
    gaps: usize,
    caught: usize,
    controlled: usize,
    retries: usize,
    interventions: usize,
    recovered: usize,
    replays: usize,
    spent: u64,
    held: u64,
    tokens: u64,
    elapsed: u64,
    per_result: Option<u64>,
}
#[derive(Default, Serialize)]
struct Pair {
    solo: Summary,
    team: Summary,
}
impl Pair {
    // At least three distinct inputs and a margin of two results. When
    // both always succeed, API savings are only a weak tie-breaker.
    fn adjustment(&self) -> i32 {
        let (s, t) = (&self.solo, &self.team);
        if s.maps < 3 || s.maps != t.maps {
            return 0;
        }
        if s.accepted >= t.accepted + 2 {
            return 8;
        }
        if t.accepted >= s.accepted + 2 {
            return -8;
        }
        if s.accepted == s.maps && t.accepted == t.maps && s.spent > 0 && t.spent > 0 {
            if s.spent * 5 <= t.spent * 4 {
                return 4;
            }
            if t.spent * 5 <= s.spent * 4 {
                return -4;
            }
        }
        0
    }
}
#[derive(Default, Serialize)]
struct Report {
    all: Summary,
    groups: BTreeMap<String, Summary>,
    matched: BTreeMap<String, Pair>,
    pairs: usize,
}

struct Trial {
    cohort: String,
    group: String,
    attempts: Vec<Attempt>,
}
impl Trial {
    fn build(attempts: Vec<Attempt>) -> Option<Self> {
        let end = attempts.last()?;
        if end.cohort.is_empty() || attempts.iter().any(|a| a.hidden || a.cohort != end.cohort) {
            return None;
        }
        let mut models = BTreeSet::new();
        for a in &attempts {
            if a.solo {
                models.insert("Codex".to_owned());
            }
            models.extend(a.models.iter().cloned());
        }
        let group = match models.len() {
            0 => "none".to_owned(),
            1 => models.pop_first()?,
            _ => "team".to_owned(),
        };
        Some(Self {
            cohort: end.cohort.clone(),
            group,
            attempts,
        })
    }
    fn eligible(&self) -> bool {
        self.group != "none"
            && self
                .attempts
                .iter()
                .all(|a| !a.replay && a.held == 0 && (!a.format || a.control))
    }
}
impl Summary {
    fn add(&mut self, trial: &Trial) {
        let attempts = &trial.attempts;
        let end = attempts.last().unwrap();
        self.maps += 1;
        let retry = attempts.iter().any(|a| a.retry);
        self.retries += retry as usize;
        self.gaps += attempts.iter().any(|a| a.gap) as usize;
        self.replays += attempts.iter().any(|a| a.replay) as usize;
        let lead = attempts.iter().any(|a| !a.lead.is_empty());
        self.interventions += lead as usize;
        self.caught += attempts
            .iter()
            .any(|a| a.result == "failed" || a.control_failure) as usize;
        self.controlled += attempts.iter().any(|a| a.result == "passed") as usize;
        for a in attempts {
            self.spent += a.cost;
            self.held += a.held;
            self.tokens += a.tokens;
            self.elapsed += a.elapsed;
        }
        if end.stage == "reverted" {
            self.reverted += 1;
        } else if !end.last
            || !matches!(end.stage.as_str(), "ready" | "reviewed" | "applied")
            || !end.approved
            || !end.checked
            || (end.control && end.result != "passed")
            || end.held != 0
        {
            self.stopped += 1;
        } else if end.manual {
            self.manual += 1;
        } else if end.format && !end.control {
            self.format += 1;
        } else if end.audit && !end.audited {
            self.stopped += 1;
        } else {
            self.accepted += 1;
            self.recovered += attempts.iter().any(|a| a.lead == "resolved") as usize;
            if !retry && !attempts.iter().any(|a| a.gap) {
                self.first += 1;
            }
        }
        // No successes or an unsettled reservation means no reliable unit cost.
        self.per_result = (self.held == 0 && self.accepted > 0)
            .then(|| (self.spent + self.accepted as u64 / 2) / self.accepted as u64);
    }
}
fn summarize(trials: Vec<Trial>) -> Report {
    let mut r = Report::default();
    let mut cohorts: BTreeMap<&str, BTreeMap<&str, &Trial>> = BTreeMap::new();
    for trial in &trials {
        r.all.add(trial);
        r.groups.entry(trial.group.clone()).or_default().add(trial);
        if trial.eligible() {
            // One latest result per arm per task. Never select by outcome.
            cohorts
                .entry(&trial.cohort)
                .or_default()
                .insert(&trial.group, trial);
        }
    }
    for arms in cohorts
        .values()
        .filter(|arms| arms.contains_key("team") && arms.len() > 1)
    {
        r.pairs += 1;
        for (group, trial) in arms {
            if *group == "team" {
                continue;
            }
            let pair = r.matched.entry((*group).into()).or_default();
            pair.solo.add(trial);
            pair.team.add(arms["team"]);
        }
    }
    r
}

fn collect(e: &Engine, project: &str, exclude: &str) -> Res<Option<Vec<Trial>>> {
    e.memory(project)?;
    let db = e.db.lock().unwrap();
    if !memory::enabled(&db, project)? {
        return Ok(None);
    }
    // Bound the number of maps, not the attempts within a map. Project only
    // accounting fields; prompts, code, test logs and reports stay in jobs.
    let mut stmt=db.prepare("WITH recent AS (
        SELECT json_extract(data,'$.metadata.spec.road.id') AS road
        FROM jobs WHERE json_extract(data,'$.mode')='mission' AND json_extract(data,'$.project')=?1
        AND json_extract(data,'$.metadata.spec.road.id') IS NOT NULL
        GROUP BY road ORDER BY max(rowid) DESC LIMIT 100
    )
    SELECT road,j.rowid,json_object(
        'cohort',coalesce(json_extract(data,'$.metadata.spec.road.comparison'),''),
        'stage',json_extract(data,'$.stage'),
        'result',coalesce(json_extract(data,'$.metadata.control_result'),''),
        'cost',json_extract(data,'$.cost'),'held',json_extract(data,'$.held'),
        'elapsed',json_extract(data,'$.elapsed'),'tokens',json_extract(data,'$.tokens'),
        'models',(SELECT json_group_array(DISTINCT json_extract(p.value,'$.model')) FROM json_each(data,'$.metadata.picks') p)
    ) AS sample,
    coalesce(v.hidden,0) AS hidden,
    json_extract(data,'$.metadata.spec.road.index')+1=json_extract(data,'$.metadata.spec.road.count') AS last_phase,
    json_extract(data,'$.metadata.approved') IS 1 AS approved,
    json_extract(data,'$.metadata.verified')=json_extract(data,'$.metadata.cursor') AND json_extract(data,'$.metadata.cursor')>0 AS checked,
    json_extract(data,'$.metadata.spec.check')='git' AS format_only,
    json_extract(data,'$.metadata.accept.strategy') IS 'manual' AS manual,
    json_type(data,'$.metadata.spec.acceptance') IS 'object' AS audit,
    json_extract(data,'$.metadata.accept.strategy') IS 'passed' AS audited,
    coalesce(json_extract(data,'$.metadata.spec.road.control'),'')!='' AS has_control,
    json_extract(data,'$.metadata.attempts')>0 OR json_extract(data,'$.metadata.accept.spent') IS 1 OR coalesce(json_extract(data,'$.metadata.lead.status'),'')!='' AS retry,
    EXISTS (SELECT 1 FROM json_each(data,'$.metadata.accept.reports') r,json_each(r.value,'$.items') i WHERE json_extract(i.value,'$.status')='missing') AS gap,
    EXISTS (SELECT 1 FROM json_each(data,'$.metadata.picks') p WHERE json_extract(p.value,'$.cached')=1) AS replay,
    json_type(data,'$.metadata.spec.road.team') IS NOT 'object' AS solo,
    json_extract(data,'$.metadata.spec.road.index') AS phase,
    coalesce(json_extract(data,'$.metadata.lead.status'),'') AS lead,
    coalesce(json_extract(data,'$.metadata.lead.suite'),'')=json_extract(data,'$.metadata.spec.road.control') AS control_failure
    FROM recent JOIN jobs j ON json_extract(data,'$.metadata.spec.road.id')=road
    LEFT JOIN evidence v ON v.job=j.id AND v.project=?1
    WHERE json_extract(data,'$.mode')='mission' AND json_extract(data,'$.project')=?1 ORDER BY j.rowid").map_err(err)?;
    let mut maps = BTreeMap::<String, (i64, Vec<Attempt>)>::new();
    let mut rows = stmt.query([project]).map_err(err)?;
    while let Some(row) = rows.next().map_err(err)? {
        if row.get::<_, String>(0).map_err(err)? == exclude {
            continue;
        }
        let mut a: Attempt =
            serde_json::from_str(&row.get::<_, String>("sample").map_err(err)?).map_err(err)?;
        let flag = |i: &str| {
            row.get::<_, Option<bool>>(i)
                .map(|v| v.unwrap_or(false))
                .map_err(err)
        };
        a.hidden = flag("hidden")?;
        a.last = flag("last_phase")?;
        a.approved = flag("approved")?;
        a.checked = flag("checked")?;
        a.format = flag("format_only")?;
        a.manual = flag("manual")?;
        a.audit = flag("audit")?;
        a.audited = flag("audited")?;
        a.control = flag("has_control")?;
        a.retry = flag("retry")?;
        a.gap = flag("gap")?;
        a.replay = flag("replay")?;
        a.solo = flag("solo")?;
        a.lead = row.get("lead").map_err(err)?;
        a.control_failure = !a.lead.is_empty() && flag("control_failure")?;
        let entry = maps.entry(row.get(0).map_err(err)?).or_default();
        entry.0 = row.get(1).map_err(err)?;
        a.retry |= entry.1.len() > row.get::<_, usize>("phase").map_err(err)?;
        entry.1.push(a);
    }
    drop(rows);
    drop(stmt);
    drop(db);
    let mut ordered = maps.into_values().collect::<Vec<_>>();
    ordered.sort_by_key(|x| x.0);
    Ok(Some(
        ordered
            .into_iter()
            .filter_map(|(_, m)| Trial::build(m))
            .collect(),
    ))
}

pub(crate) fn report(e: &Engine, project: &str) -> Res<Value> {
    Ok(json!(collect(e, project, "")?.map(summarize)))
}

pub(crate) fn adjustments(
    e: &Engine,
    project: &str,
    id: &str,
    team: &mission::director::Team,
) -> Res<BTreeMap<String, i32>> {
    if team.quality != "auto" || team.models.len() < 2 {
        return Ok(BTreeMap::new());
    }
    let Some(mut trials) = collect(e, project, id)? else {
        return Ok(BTreeMap::new());
    };
    trials.retain(|t| {
        t.attempts.iter().all(|a| {
            a.models.iter().all(|m| team.models.contains(m))
                && (!a.solo || team.models.iter().any(|m| m == "Codex"))
        })
    });
    Ok(summarize(trials)
        .matched
        .into_iter()
        .filter_map(|(model, pair)| {
            let delta = pair.adjustment();
            (delta != 0).then_some((model, delta))
        })
        .collect())
}
#[tauri::command]
pub fn team_quality(state: State<'_, Engine>, project: String) -> Res<Value> {
    report(&state, &project)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn attempt() -> Attempt {
        Attempt {
            cohort: "A".into(),
            models: vec!["Claude".into()],
            stage: "ready".into(),
            last: true,
            approved: true,
            checked: true,
            cost: 1200,
            ..Default::default()
        }
    }
    #[test]
    fn only_distinct_matched_tasks_change_the_continuity_preference() {
        let trials = |count, stage: &str| {
            let mut rows = vec![];
            for id in 0..count {
                for _ in 0..2 {
                    let solo = Attempt {
                        cohort: id.to_string(),
                        stage: stage.into(),
                        ..attempt()
                    };
                    let team = Attempt {
                        cohort: id.to_string(),
                        models: vec!["Claude".into(), "Gemini".into()],
                        cost: 2000,
                        ..attempt()
                    };
                    for a in [solo, team] {
                        rows.push(Trial::build(vec![a]).unwrap());
                    }
                }
            }
            summarize(rows)
        };
        assert_eq!(trials(2, "paused").matched["Claude"].adjustment(), 0);
        assert_eq!(trials(3, "paused").matched["Claude"].adjustment(), -8);
        assert_eq!(trials(3, "ready").matched["Claude"].adjustment(), 4);
    }
    #[test]
    fn accounting_folds_retries_and_charges_stops_without_rewarding_weak_signals() {
        let mut runs = vec![];
        for name in ["paused", "reverted", "manual", "format", "success"] {
            let mut a = attempt();
            let mut chain = vec![];
            match name {
                "manual" => a.manual = true,
                "format" => a.format = true,
                "success" => {
                    chain.push(Attempt {
                        stage: "paused".into(),
                        ..attempt()
                    });
                    a.retry = true
                }
                _ => a.stage = name.into(),
            }
            chain.push(a);
            runs.push(Trial::build(chain).unwrap());
        }
        let r = summarize(runs).all;
        assert_eq!((r.maps, r.accepted, r.first, r.retries), (5, 1, 0, 1));
        assert_eq!(r.per_result, Some(7200));
        assert_eq!((r.manual, r.format, r.reverted, r.stopped), (1, 1, 1, 1));
    }
    #[test]
    fn no_cross_cohort_comparison_or_cache_credit_and_no_estimate_with_open_reserve() {
        assert!(Trial::build(vec![
            Attempt {
                hidden: true,
                ..attempt()
            },
            attempt()
        ])
        .is_none());
        assert!(Trial::build(vec![Attempt {
            cohort: String::new(),
            ..attempt()
        }])
        .is_none());
        let team = || Attempt {
            models: vec!["Claude".into(), "Gemini".into()],
            ..attempt()
        };
        let r = summarize(
            [
                attempt(),
                Attempt {
                    cohort: "B".into(),
                    ..team()
                },
                Attempt { held: 1, ..team() },
                Attempt {
                    replay: true,
                    ..team()
                },
            ]
            .into_iter()
            .map(|a| Trial::build(vec![a]).unwrap())
            .collect(),
        );
        assert_eq!(r.pairs, 0);
        assert_eq!(r.all.per_result, None);
        assert_eq!(r.all.replays, 1);
        let tmp = tempfile::tempdir().unwrap();
        let e = Engine::open(tmp.path().join("db")).unwrap();
        let project = e.register(tmp.path()).unwrap();
        e.db.lock()
            .unwrap()
            .execute("INSERT INTO learning VALUES (?,0)", [&project])
            .unwrap();
        assert!(report(&e, &project).unwrap().is_null());
    }
}
