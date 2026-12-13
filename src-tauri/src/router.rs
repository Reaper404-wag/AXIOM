//! Offline team selection. No provider calls, shell commands from models or persisted credentials.
use super::*;
use crate::{
    author::Author,
    code_map::{intent, Map, Match},
    mission::Spec,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub model: String,
    pub price: u64,
    pub cached: bool,
    pub prior_ok: u32,
    pub prior_errors: u32,
    #[serde(default)]
    pub evidence_bonus: i32,
    pub score: i32,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub task: String,
    pub author: Author,
    pub focus: Vec<Match>,
    pub options: Vec<Choice>,
    pub kind: String,
    pub reason: String,
    pub serial: bool,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub base: String,
    pub groups: Vec<Vec<Step>>,
    pub available: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acceptance_floor: Option<u64>,
    pub reserve: u64,
    pub indexed: usize,
    pub reused: usize,
    pub fingerprint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph: Option<graph::Graph>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<decisions::Rule>,
}
impl Plan {
    pub fn waves(&self) -> Vec<Vec<String>> {
        self.groups
            .iter()
            .map(|g| g.iter().map(|s| s.task.clone()).collect())
            .collect()
    }
    pub fn ordered(&self) -> impl Iterator<Item = &Step> {
        self.groups.iter().flatten()
    }
    pub fn verify(&self, spec: &Spec, base: &str) -> Res<()> {
        if self.acceptance_floor
            != mission::acceptance::allowance(spec, &spec.planned_goal(&self.rules))?
            || self.base != base
            || spec.graph != self.graph.is_some()
            || self.fingerprint != fingerprint(spec, &self.graph)
            || self.ordered().count() > 60
            || self.groups.is_empty()
            || self
                .groups
                .iter()
                .any(|g| g.is_empty() || g.len() > 2 || (!spec.parallel && g.len() > 1))
        {
            return Err("План устарел. Повторите подбор / Recalculate the plan".into());
        }
        let wanted = steps(spec)?;
        if let Some(g) = &self.graph {
            g.validate(&wanted, spec.parallel, self.waves())?;
        } else if self.ordered().map(|s| &s.task).ne(wanted.iter()) {
            return Err("План изменён / Task mismatch".into());
        }
        for group in &self.groups {
            let mut used = BTreeSet::new();
            for s in group {
                if s.author.model != "Codex" && s.author.files.is_empty() {
                    return Err("Missing file scope".into());
                }
                for name in &s.author.files {
                    if !used.insert(name.to_lowercase()) {
                        return Err("Overlapping edits".into());
                    }
                }
            }
        }
        Ok(())
    }
}
fn fingerprint(spec: &Spec, graph: &Option<graph::Graph>) -> String {
    match graph {
        Some(g) if spec.replan => editor::digest(json!([binding(spec), g, "replan"]).to_string()),
        Some(g) => editor::digest(json!([binding(spec), g]).to_string()),
        None => binding(spec),
    }
}
fn binding(spec: &Spec) -> String {
    let original = base_binding(spec);
    if let Some(policy) = &spec.acceptance {
        return editor::digest(json!([original, policy, spec.check]).to_string());
    }
    original
}
fn base_binding(spec: &Spec) -> String {
    if spec.compact || !spec.alternates.is_empty() {
        return editor::digest(
            json!([
                spec.project,
                spec.task,
                spec.steps,
                spec.parallel,
                spec.excerpt,
                spec.quality,
                spec.cache,
                spec.compact,
                spec.alternates
            ])
            .to_string(),
        );
    }
    editor::digest(
        json!([
            spec.project,
            spec.task,
            spec.steps,
            spec.parallel,
            spec.excerpt,
            spec.quality,
            spec.cache
        ])
        .to_string(),
    )
}

fn steps(spec: &Spec) -> Res<Vec<String>> {
    if spec.task.trim().is_empty() || spec.task.len() > 16000 || spec.steps.len() > 48000 {
        return Err("Проверьте задачу / Invalid task".into());
    }
    if spec.steps.trim().is_empty() {
        return Ok(vec![spec.task.clone()]);
    }
    let out: Vec<_> = spec
        .steps
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_start_matches('+').trim().to_owned())
        .collect();
    if !(1..=60).contains(&out.len()) || out.iter().any(|s| s.is_empty() || s.len() > 8000) {
        return Err("1–60 задач / steps".into());
    }
    Ok(out)
}

type History = BTreeMap<String, (u32, u32)>;
fn history(e: &Engine, path: &str) -> Res<History> {
    let db = e.db.lock().unwrap();
    let mut q = db
        .prepare(
            "SELECT json_extract(w.data,'$.engine_model'), json_extract(w.data,'$.stage')
         FROM jobs w JOIN jobs parent ON parent.id=json_extract(w.data,'$.source')
         WHERE json_extract(w.data,'$.project')=?
           AND json_extract(w.data,'$.mode')='worker'
           AND json_extract(w.data,'$.stage') IN ('done','error')
           AND coalesce(json_extract(parent.data,'$.metadata.spec.demo'),0)=0
           AND coalesce(json_extract(w.data,'$.metadata.cacheHit'),0)=0
         ORDER BY w.created DESC LIMIT 50",
        )
        .map_err(err)?;
    let rows = q
        .query_map([path], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                r.get::<_, String>(1)?,
            ))
        })
        .map_err(err)?;
    let mut stats = History::new();
    for row in rows {
        let (mut model, stage) = row.map_err(err)?;
        if model.starts_with("gpt-") || model.to_lowercase().contains("codex") {
            model = "Codex".into()
        }
        let entry = stats.entry(model).or_default();
        match stage.as_str() {
            "done" => entry.0 += 1,
            "error" => entry.1 += 1,
            _ => {}
        }
    }
    Ok(stats)
}

pub(crate) fn preference(policy: &str, kind: &str, model: &str) -> i32 {
    // Transparent preferences, not provider performance benchmarks.
    let order = match (policy, kind) {
        ("economy", _) => ["Ollama", "Codex", "DeepSeek", "Gemini", "Claude"],
        ("quality", "code") => ["Codex", "Claude", "Gemini", "DeepSeek", "Ollama"],
        ("quality", _) => ["Claude", "Codex", "Gemini", "DeepSeek", "Ollama"],
        (_, "docs") => ["Ollama", "Gemini", "DeepSeek", "Claude", "Codex"],
        (_, "tests") => ["Claude", "Codex", "Gemini", "DeepSeek", "Ollama"],
        _ => ["Codex", "Claude", "Ollama", "DeepSeek", "Gemini"],
    };
    50 - 10 * order.iter().position(|&m| m == model).unwrap_or(5) as i32
}

pub(crate) fn target(hits: &[Match]) -> Vec<String> {
    let Some(top) = hits.first() else {
        return vec![];
    };
    match top.source.as_str() {
        "path" => hits
            .iter()
            .filter(|h| h.source == "path")
            .map(|h| h.name.clone())
            .collect(),
        "filename" | "definition"
            if hits.iter().filter(|h| h.source == top.source).count() == 1 =>
        {
            vec![top.name.clone()]
        }
        _ => vec![],
    }
}
pub(crate) fn explicit_paths_resolved(task: &str, names: &[String]) -> bool {
    let query = task.replace('\\', "/").to_lowercase();
    let references = query
        .split(|c: char| !(c.is_alphanumeric() || "_-/.".contains(c)))
        .map(|w| w.trim_matches('.').trim_start_matches('/'))
        .filter(|w| {
            w.rsplit_once('.').is_some_and(|(_, suffix)| {
                matches!(
                    suffix,
                    "rs" | "ts"
                        | "tsx"
                        | "js"
                        | "jsx"
                        | "mjs"
                        | "py"
                        | "md"
                        | "json"
                        | "yaml"
                        | "yml"
                        | "toml"
                        | "html"
                        | "css"
                        | "vue"
                        | "go"
                        | "cpp"
                        | "kt"
                        | "java"
                        | "cs"
                        | "c"
                        | "h"
                        | "sql"
                        | "rb"
                        | "php"
                        | "swift"
                        | "svelte"
                )
            })
        });
    for file in references {
        if !names.iter().any(|n| {
            n.to_lowercase() == file
                || (!file.contains('/') && n.to_lowercase().ends_with(&format!("/{file}")))
        }) {
            return false;
        }
    }
    true
}

fn price(s: &Step) -> u64 {
    s.options
        .iter()
        .find(|c| c.model == s.author.model)
        .unwrap()
        .price
}
pub(crate) fn choose(steps: &mut [Step], available: u64, economy: bool) -> Res<u64> {
    // Pareto frontier for up to sixty tasks. Preserve cheaper alternatives until all steps fit.
    let mut frontier = BTreeMap::from([(0u64, (0i32, Vec::<usize>::new()))]);
    for step in steps.iter() {
        let mut next = BTreeMap::new();
        for (sum, (score, route)) in frontier {
            for (i, c) in step.options.iter().enumerate() {
                let cost = sum.saturating_add(c.price);
                if cost > available {
                    continue;
                }
                let value = score + c.score;
                let entry = next.entry(cost).or_insert((i32::MIN, vec![]));
                if value > entry.0 {
                    let mut r = route.clone();
                    r.push(i);
                    *entry = (value, r)
                }
            }
        }
        let mut best = i32::MIN;
        next.retain(|_, (score, _)| {
            if *score > best {
                best = *score;
                true
            } else {
                false
            }
        });
        frontier = next;
    }
    let Some((total, (_, selected))) = (if economy {
        frontier.pop_first()
    } else {
        frontier.pop_last()
    }) else {
        return Err("Нет команды в заданном бюджете / No affordable team".into());
    };
    for (s, index) in steps.iter_mut().zip(selected) {
        let choice = &s.options[index];
        s.author.model = choice.model.clone();
        s.reason = if choice.cached {
            "cache"
        } else if economy && index != 0 {
            "economy"
        } else if index != 0 {
            "budget"
        } else if s.author.files.is_empty() {
            "workspace"
        } else if choice.model == "Ollama" {
            "local"
        } else {
            "policy"
        }
        .into();
        if choice.model == "Codex" {
            s.author.files.clear()
        }
        debug_assert_eq!(price(s), choice.price);
    }
    Ok(total)
}

pub fn propose(e: &Engine, spec: &Spec, models: &[String], local_model: &str) -> Res<Plan> {
    e.memory(&spec.project)?;
    let dir = Path::new(&spec.project);
    let rules = decisions::rules(e, &spec.project)?;
    if let Some(p) = &spec.acceptance {
        p.validate()?;
    }
    let goal = spec.planned_goal(&rules);
    let input = steps(spec)?;
    let (tasks, edges) = if spec.graph {
        if spec.steps.trim().is_empty() {
            return Err("Добавьте шаги / Add steps".into());
        }
        graph::parse(&input)?
    } else {
        (input, vec![])
    };
    if models.is_empty() || models.len() > 5 {
        return Err("Выберите модели / Select models".into());
    }
    let base = ws::clean(dir)?;
    let available = spec
        .budget
        .saturating_sub(advisors::used(e)?)
        .min(spec.run_limit.unwrap_or(u64::MAX));
    let index = context::refresh(e, &spec.project)?;
    let map = Map::build(e, &spec.project)?;
    let stats = history(e, &spec.project)?;
    let evidence = memory::outcomes(e, &spec.project)?;
    let mut all = vec![];
    let mut touches = BTreeSet::new();
    let mut ranked = Vec::new();
    let mut scopes = Vec::new();
    for task in tasks {
        let focus = map.rank(e, &spec.project, &task)?;
        let names = target(&focus);
        for name in &names {
            decisions::allow(&rules, name)?;
        }
        if spec.graph {
            scopes.push(
                if explicit_paths_resolved(&task, &names) && names.len() <= 8 {
                    names.clone()
                } else {
                    vec![]
                },
            );
        }
        ranked.push(Some((task, focus, names)));
    }
    let graph = if spec.graph {
        Some(graph::Graph::plan(edges, &scopes, &map, spec.parallel)?)
    } else {
        None
    };
    let order: Vec<usize> = match &graph {
        Some(g) => g.order.iter().flatten().map(|id| id - 1).collect(),
        None => (0..ranked.len()).collect(),
    };
    for id in order {
        let (task, focus, names) = ranked[id].take().ok_or("Duplicate task")?;
        let kind = intent(&task);
        // Never send a partial list when the step names additional unknown paths.
        let complete = explicit_paths_resolved(&task, &names);
        let scope = author::load(dir, &names)
            .ok()
            .filter(|_| complete)
            .filter(|s| author::check_tracking(dir, s).is_ok());
        let prompt = scope
            .as_ref()
            .map(|s| compact::packet(s, &goal, &task, &spec.excerpt, spec.compact).body);
        let mut options = vec![];
        for model in models {
            let (price, cached) = if model == "Codex" {
                (0, false)
            } else {
                let Some(body) = &prompt else { continue };
                let key = if model == "Ollama" {
                    if local_model.trim().is_empty() {
                        continue;
                    }
                    local_model
                } else {
                    "preview"
                };
                let cacheable = spec.cache && names.iter().all(|n| !touches.contains(n));
                let ticket =
                    advisors::Ticket::prepare(e, &spec.project, model, key, body, cacheable)?;
                (ticket.price, ticket.hit())
            };
            let (prior_ok, prior_errors) = stats.get(model).copied().unwrap_or_default();
            let history_bonus = (prior_ok as i32 * 2 - prior_errors as i32 * 7).clamp(-24, 12);
            let (tested, failed) = evidence
                .get(&(model.clone(), kind.into()))
                .copied()
                .unwrap_or_default();
            let evidence_bonus = (tested * 5 - failed * 8).clamp(-25, 20);
            let score = preference(&spec.quality, kind, model)
                + evidence_bonus
                + history_bonus
                + if cached { 200 } else { 0 };
            options.push(Choice {
                model: model.clone(),
                price,
                cached,
                prior_ok,
                prior_errors,
                evidence_bonus,
                score,
            });
        }
        if options.is_empty() {
            return Err(format!("Уточните путь к файлу или разрешите Codex / Specify a tracked file or enable Codex · {}",task.chars().take(100).collect::<String>()));
        }
        options.sort_by_key(|c| (std::cmp::Reverse(c.score), c.price, c.model.clone()));
        touches.extend(names.clone());
        let author = Author {
            files: if scope.is_some() { names } else { vec![] },
            model: String::new(),
        };
        all.push(Step {
            task,
            author,
            focus,
            options,
            kind: kind.into(),
            serial: false,
            reason: String::new(),
        });
    }
    let acceptance_floor = mission::acceptance::allowance(spec, &goal)?;
    if !spec.cache && acceptance_floor.unwrap_or(0) > available {
        return Err("Не хватает бюджета на приёмку / Acceptance budget insufficient".into());
    }
    let reserve = choose(
        &mut all,
        available.saturating_sub(acceptance_floor.unwrap_or(0)),
        spec.quality == "economy",
    )?;
    let mut groups: Vec<Vec<Step>> = vec![];
    if let Some(g) = &graph {
        let mut it = all.into_iter();
        for wave in &g.order {
            groups.push(it.by_ref().take(wave.len()).collect());
        }
    } else {
        for mut step in all {
            if spec.parallel {
                if let Some(last) = groups.last_mut().filter(|g| g.len() == 1) {
                    let a = target(&last[0].focus);
                    let b = target(&step.focus);
                    if !a.is_empty()
                        && !b.is_empty()
                        && explicit_paths_resolved(&last[0].task, &a)
                        && explicit_paths_resolved(&step.task, &b)
                        && !a.iter().any(|x| b.iter().any(|y| map.linked(x, y)))
                    {
                        last.push(step);
                        continue;
                    }
                    step.serial = true;
                }
            }
            groups.push(vec![step]);
        }
    }
    if ws::clean(dir)? != base {
        return Err("Проект изменился / Project changed".into());
    }
    Ok(Plan {
        base,
        groups,
        reserve,
        acceptance_floor,
        available,
        indexed: index["files"].as_u64().unwrap_or(0) as usize,
        reused: index["hits"].as_u64().unwrap_or(0) as usize,
        rules,
        fingerprint: fingerprint(spec, &graph),
        graph,
    })
}

#[tauri::command]
pub async fn route_mission(
    state: State<'_, Engine>,
    spec: Spec,
    mut models: Vec<String>,
    local_model: String,
) -> Res<Plan> {
    let (_lease, _rx) = state.acquire("routing")?;
    if providers::executable().is_none() {
        if spec.acceptance.as_ref().is_some_and(|p| p.model == "Codex") {
            return Err("Codex CLI unavailable".into());
        }
        models.retain(|m| m != "Codex")
    }
    propose(&state, &spec, &models, &local_model)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn project(root: &Path) -> (Engine, Spec) {
        let e = Engine::open(root.join("db")).unwrap();
        let dir = root.join("sample");
        fs::create_dir(&dir).unwrap();
        ws::init(&dir, true).unwrap();
        fs::write(
            dir.join("billing.ts"),
            "export function computeInvoice(amount: number) { return amount; }\n",
        )
        .unwrap();
        fs::write(
            dir.join("cart.ts"),
            "import {computeInvoice} from './billing';\nexport const total = computeInvoice(10);\n",
        )
        .unwrap();
        fs::write(dir.join("README.md"), "Documentation\n").unwrap();
        fs::write(dir.join(".env.json"), "computeInvoice").unwrap();
        ws::git(&dir, &["add", "-A"]).unwrap();
        ws::git(
            &dir,
            &[
                "-c",
                "user.name=AXIOM",
                "-c",
                "user.email=local@axiom.invalid",
                "commit",
                "--no-gpg-sign",
                "-m",
                "fixture",
            ],
        )
        .unwrap();
        let spec = Spec {
            project: e.register(&dir).unwrap(),
            task: "Improve pricing".into(),
            quality: "balanced".into(),
            parallel: true,
            budget: 200_000,
            run_limit: Some(100_000),
            cache: true,
            ..Default::default()
        };
        (e, spec)
    }
    #[test]
    fn history_excludes_demo_and_cache_hits() {
        let d = tempfile::tempdir().unwrap();
        let e = Engine::open(d.path().join("db")).unwrap();
        for (i, (demo, hit, status)) in [
            (true, false, "done"),
            (false, true, "done"),
            (false, false, "done"),
            (false, false, "error"),
        ]
        .into_iter()
        .enumerate()
        {
            let id = format!("job-{i}");
            e.save(
                &Job {
                    id: id.clone(),
                    metadata: json!({"spec":{"demo":demo}}),
                    ..Default::default()
                },
                true,
            )
            .unwrap();
            e.save(
                &Job {
                    id: format!("{id}-1"),
                    source: id,
                    mode: "worker".into(),
                    stage: status.into(),
                    project: "p".into(),
                    engine_model: "Codex".into(),
                    metadata: json!({"cacheHit":hit}),
                    ..Default::default()
                },
                true,
            )
            .unwrap();
        }
        assert_eq!(history(&e, "p").unwrap()["Codex"], (1, 1));
        assert!(history(&e, "other").unwrap().is_empty());
    }
    #[test]
    fn symbols_and_serialization() {
        let d = tempfile::tempdir().unwrap();
        let (e, mut spec) = project(d.path());
        spec.steps = "Fix computeInvoice\nUpdate cart.ts\nExplain in README.md".into();
        let pool = ["Codex", "Claude", "Gemini"].map(String::from);
        let plan = propose(&e, &spec, &pool, "").unwrap();
        let first = &plan.groups[0][0];
        assert_eq!(first.focus[0].name, "billing.ts");
        assert_eq!(first.focus[0].line, 1);
        assert!(first.focus[0].related.iter().any(|s| s.contains("cart.ts")));
        assert_eq!(plan.groups[0].len(), 1);
        assert!(plan.groups[1][0].serial);
        assert_eq!(plan.groups[1].len(), 2);
        assert_eq!(plan.groups[1][1].author.model, "Gemini");
        assert!(!json!(plan).to_string().contains(".env"));
        assert_eq!(propose(&e, &spec, &pool, "").unwrap().reused, 4);
        assert!(plan.verify(&spec, "another-base").is_err());
        spec.steps = "new".into();
        assert!(plan.verify(&spec, &plan.base).is_err());
    }
    #[test]
    fn no_guessed_external_context() {
        let d = tempfile::tempdir().unwrap();
        let (e, mut spec) = project(d.path());
        spec.task = "Новая архитектура проекта".into();
        assert!(propose(&e, &spec, &["Claude".into()], "").is_err());
        spec.run_limit = Some(0);
        let plan = propose(&e, &spec, &["Claude".into(), "Codex".into()], "").unwrap();
        assert_eq!(plan.groups[0][0].author.model, "Codex");
        spec.task = "Update README.md".into();
        assert!(propose(&e, &spec, &["Claude".into()], "").is_err());
        assert_eq!(
            propose(&e, &spec, &["Claude".into(), "Ollama".into()], "local")
                .unwrap()
                .groups[0][0]
                .author
                .model,
            "Ollama"
        );
    }
    #[test]
    fn economy_and_incomplete_context() {
        let d = tempfile::tempdir().unwrap();
        let (e, mut spec) = project(d.path());
        let pool = ["Claude", "DeepSeek", "Gemini"].map(String::from);
        spec.task = "Fix billing.ts and missing.ts".into();
        assert!(propose(&e, &spec, &pool, "").is_err());
        spec.task = "Fix billing.ts".into();
        spec.quality = "economy".into();
        let plan = propose(&e, &spec, &pool, "").unwrap();
        let row = &plan.groups[0][0];
        assert_eq!(
            price(row),
            row.options.iter().map(|o| o.price).min().unwrap()
        );
        assert_eq!(plan.reserve, price(row));
    }
    #[test]
    fn uses_whole_plan_budget() {
        let d = tempfile::tempdir().unwrap();
        let (e, mut spec) = project(d.path());
        spec.steps = "Fix billing.ts\nAdd docs to README.md".into();
        spec.run_limit = Some(10_000);
        let plan = propose(&e, &spec, &["Claude".into(), "Gemini".into()], "").unwrap();
        assert!(plan.reserve <= 10000);
        assert!(plan.ordered().all(|s| s.author.model == "Gemini"));
        assert_eq!(plan.groups[0][0].reason, "budget");
        assert_eq!(advisors::used(&e).unwrap(), 0);
    }
    #[test]
    fn graph_uses_real_references_and_rejects_changed_plan() {
        let d = tempfile::tempdir().unwrap();
        let (e, mut spec) = project(d.path());
        let view = code_map::inspect(&e, &spec.project, Some("billing.ts"), true).unwrap();
        assert_eq!(view["impact"][0]["path"], "cart.ts");
        assert_eq!(view["impact"][0]["symbol"], "computeInvoice");
        assert!(!view.to_string().contains(".env.json"));
        spec.graph = true;
        spec.steps = "Fix billing.ts\nUpdate cart.ts\nExplain in README.md\nClean cart.ts".into();
        let mut plan = propose(&e, &spec, &["Codex".into()], "").unwrap();
        plan.verify(&spec, &plan.base).unwrap();
        let graph = plan.graph.as_mut().unwrap();
        assert_eq!(graph.order, vec![vec![1, 3], vec![2], vec![4]]);
        assert_eq!(json!(graph.edges)[0]["reason"], "symbol");
        assert_eq!(json!(graph.edges)[1]["reason"], "file");
        graph.edges.clear();
        assert!(plan.verify(&spec, &plan.base).is_err());
    }
    #[tokio::test]
    async fn sequential_cached_steps_change_models() {
        cached_pair(false).await;
    }
    #[tokio::test]
    async fn forward_dependency_checks_before_consumer_even_at_interval_zero() {
        cached_pair(true).await;
    }
    async fn cached_pair(graph: bool) {
        let d = tempfile::tempdir().unwrap();
        let (e, mut spec) = project(d.path());
        spec.graph = graph;
        spec.steps = if graph {
            "[2] Update README.md\nFix price.js"
        } else {
            "Fix price.js\nUpdate README.md"
        }
        .into();
        spec.parallel = false;
        spec.minutes = 1;
        spec.reserve = 20;
        spec.check = "git".into();
        spec.id = "10000000-0000-0000-0000-000000000075".into();
        let mut keys = BTreeMap::new();
        for (step, model, file, find, replace) in [
            (
                "Fix price.js",
                "Claude",
                "price.js",
                "total - discountPercent;",
                "total - total * discountPercent / 100;",
            ),
            (
                "Update README.md",
                "Gemini",
                "README.md",
                "Documentation",
                "Updated documentation",
            ),
        ] {
            let scope = author::load(Path::new(&spec.project), &[file.to_owned()]).unwrap();
            let body = author::prompt(&scope, &spec.task, step, "");
            let ticket =
                advisors::Ticket::prepare(&e, &spec.project, model, "offline", &body, true)
                    .unwrap();
            let reply = advisors::Reply {
                text: json!({"summary":"ok","edits":[{"path":file,"find":find,"replace":replace}]})
                    .to_string(),
                input: 22,
                output: 11,
                cost: 120,
                cached: 0,
                written: 0,
            };
            ticket.remember(&e, &reply);
            keys.insert(model.to_string(), "offline".to_string());
        }
        spec.run_limit = Some(0);
        let plan = propose(
            &e,
            &spec,
            &["Claude".into(), "Gemini".into(), "Codex".into()],
            "",
        )
        .unwrap();
        assert!(plan.ordered().all(|s| s.reason == "cache"));
        spec.route = Some(plan);
        let id = mission::begin(&e, spec, keys).await.unwrap();
        let job = e.get(&id).unwrap();
        assert_eq!(job.stage, "ready", "{}", job.error);
        assert_eq!(job.cost, 0);
        assert_eq!(job.cached, 44);
        assert_eq!(
            job.metadata["gates"].as_array().unwrap().len(),
            if graph { 2 } else { 1 }
        );
        assert_eq!(
            job.metadata["waves"],
            json!([["Fix price.js"], ["Update README.md"]])
        );
        if graph {
            assert_eq!(
                job.metadata["spec"]["route"]["graph"]["order"],
                json!([[2], [1]])
            );
        }
        assert!(job.diff.contains("Updated documentation") && job.diff.contains(" / 100"));
        assert_eq!(ws::clean(Path::new(&job.project)).unwrap(), job.base);
    }
}
