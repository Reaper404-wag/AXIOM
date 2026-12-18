//! Single entry point. Planning is read-only. Only a confirmed, fresh proposal
//! becomes a normal roadmap, with its usual budget, stop and recovery rules.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Deserialize)]
pub struct Request {
    project: String,
    goal: String,
    id: String,
    reserve: u8,
    budget: u64,
    #[serde(default)]
    skills: Vec<String>,
    #[serde(default)]
    excerpt: String,
    #[serde(default)]
    architect: bool,
    #[serde(default)]
    solo: bool,
}
#[derive(Serialize, Deserialize)]
pub struct Draft {
    project: String,
    plan: Plan,
    base: String,
    policy: String,
    previous: String,
    budget: u64,
}
fn stale() -> String {
    "Проект или назначения изменились. Пересчитайте план / Project or assignments changed. Refresh plan".into()
}

fn current(e: &Engine, path: &str) -> Res<(String, String, String)> {
    let id: Option<String> =
        e.db.lock()
            .unwrap()
            .query_row("SELECT id FROM roads WHERE project=?", [path], |r| r.get(0))
            .optional()
            .map_err(err)?;
    let Some(id) = id else {
        return Ok(Default::default());
    };
    let r = load(e, &id)?;
    if r.batch.as_ref().is_some_and(|b| !b.retired) {
        return Err("Этап уже открыт. Завершите его в разделе «Цикл проекта» / Finish the active project cycle first".into());
    }
    let costs = totals(e, &id)?;
    if costs.held > 0 {
        return Err("Сначала сверьте расходы текущей карты / Resolve open charges first".into());
    }
    let fingerprint = editor::digest(json!([r, progress(e, &id)?, costs.spent]).to_string());
    Ok((
        id,
        if r.batch.is_none() {
            r.plan.goal
        } else {
            String::new()
        },
        fingerprint,
    ))
}

fn suites(dir: &Path, files: &BTreeSet<&str>) -> Vec<&'static str> {
    let mut list = vec![];
    if files.contains("Cargo.toml") {
        list.push("cargo")
    }
    let npm = files.contains("package.json")
        && ws::read(dir, "package.json")
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .is_some_and(|j| {
                j["scripts"]["test"]
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty() && !s.contains("no test specified"))
            });
    if npm {
        list.push("npm")
    } else if files.iter().any(|f| {
        let name = f.rsplit('/').next().unwrap_or("");
        let Some((stem, ext)) = name.rsplit_once('.') else {
            return false;
        };
        matches!(ext, "js" | "mjs" | "cjs")
            && (stem == "test"
                || stem.ends_with(".test")
                || stem.starts_with("test-")
                || stem.ends_with("-test")
                || f.split('/').any(|v| v == "test"))
    }) {
        list.push("node")
    }
    if files
        .iter()
        .filter(|f| {
            f.ends_with(".py") && f.rsplit('/').next().is_some_and(|n| n.starts_with("test"))
        })
        .take(32)
        .any(|f| ws::read(dir, f).is_ok_and(|s| s.contains("unittest")))
    {
        list.push("python")
    }
    list
}
fn relevant(file: &str, check: &str) -> bool {
    let ext = file.rsplit('.').next().unwrap_or("");
    match check {
        "cargo" => ext == "rs" || file == "Cargo.toml",
        "python" => ext == "py",
        "npm" | "node" => {
            matches!(
                ext,
                "js" | "jsx" | "tsx" | "ts" | "mjs" | "cjs" | "vue" | "svelte"
            ) || file == "package.json"
        }
        _ => false,
    }
}
// Only an explicit tracked path can take the shortcut. Ambiguous or multi-file
// requests, skills and editor selections go through the read-only architect.
fn direct(req: &Request, files: &BTreeSet<&str>, checks: &[&str]) -> Option<Plan> {
    let goal = req.goal.trim();
    if req.architect
        || !req.skills.is_empty()
        || !req.excerpt.is_empty()
        || checks.is_empty()
        || goal.len() > 300
        || goal.contains(['\n', '\r', ';', '?', '+'])
        || goal.starts_with('-')
    {
        return None;
    }
    let query = goal.replace('\\', "/");
    let paths: BTreeSet<_> = query
        .split(|c: char| !(c.is_alphanumeric() || "_-/.".contains(c)))
        .map(|w| w.trim_end_matches('.').trim_start_matches("./"))
        .filter(|w| {
            w.rsplit_once('.')
                .is_some_and(|(_, s)| s.chars().any(char::is_alphabetic))
        })
        .collect();
    if paths.len() != 1 {
        return None;
    }
    let file = *paths.first()?;
    if !files.contains(file) || !crate::router::explicit_paths_resolved(goal, &[file.into()]) {
        return None;
    }
    author::validate(file).ok()?;
    let check = checks
        .iter()
        .find(|c| relevant(file, c))
        .copied()
        .unwrap_or(checks[0]);
    Some(Plan {
        goal: goal.into(),
        phases: vec![Phase {
            title: file.into(),
            steps: goal.into(),
            files: file.into(),
            after: vec![],
            meta: None,
        }],
        check: check.into(),
        control: String::new(),
        lead: false,
        team: None,
        minutes: 20,
        reserve: req.reserve,
        design: None,
    })
}

pub(super) fn fix_tests(plan: &Plan) -> bool {
    let goal = plan.goal.trim_start().to_lowercase();
    plan.team.is_some()
        && plan.check != "git"
        && [
            "fix failing test",
            "fix the failing test",
            "repair failing test",
            "исправь падающ",
            "почини падающ",
            "исправить падающ",
            "починить падающ",
            "исправь упавш",
            "почини упавш",
        ]
        .iter()
        .any(|prefix| goal.starts_with(prefix))
        && (goal.contains("тест") || goal.contains("test"))
}

fn forecast(e: &Engine, d: &Draft, keys: &Keys) -> Res<Value> {
    d.plan.validate()?;
    check_files(e, &d.project, &d.plan)?;
    if d.plan.team.is_none() {
        return Ok(Value::Null);
    }
    let temp = Road {
        fix_tests: fix_tests(&d.plan),
        id: "preview".into(),
        project: d.project.clone(),
        plan: d.plan.clone(),
        batch: None,
        base: String::new(),
        policy: String::new(),
        deadline: 0,
    };
    preview(e, &temp, keys, d.budget)
}
fn binding(d: &Draft, quote: &Value, revision: &str) -> String {
    editor::digest(json!([d, quote, revision]).to_string())
}

async fn propose(e: &Engine, req: Request, keys: &Keys, cli: bool) -> Res<Value> {
    let path = &req.project;
    let cli = cli && crate::subscriptions::codex_allowed(e, path)?;
    let dir = Path::new(path);
    if !valid(&req.id)
        || req.goal.trim().is_empty()
        || req.goal.len() > 4000
        || !(5..=95).contains(&req.reserve)
        || req.budget > 1_000_000_000
    {
        return Err(
            "Проверьте задачу (до 4000 байт), резерв и лимит / Check goal, reserve and cap".into(),
        );
    }
    if e.dirty.load(std::sync::atomic::Ordering::Acquire) {
        return Err("Сохраните файлы в редакторе / Save editor changes".into());
    }
    let rules = policy(e, path)?;
    let (previous, replace, revision) = current(e, path)?;
    let base = ws::clean(dir)?;
    let tracked = ws::git(dir, &["ls-files", "--cached", "-z"])?;
    let files: BTreeSet<_> = tracked.split_terminator('\0').collect();
    let checks = suites(dir, &files);
    let mut cached = false;
    let mut plan = if let Some(plan) = direct(&req, &files, &checks) {
        plan
    } else {
        if !cli {
            return Err("Для разбора задачи нужен Codex CLI. Для прямого запуска укажите один файл из Git в проекте с тестами / Connect Codex or specify one tracked file in a tested project".into());
        }
        let request=serde_json::from_value(json!({"project":path,"id":req.id,"goal":req.goal.trim(),"reserve":req.reserve,"skills":req.skills,"excerpt":req.excerpt})).map_err(err)?;
        let result = architect::propose(e, request).await?;
        cached = result["cached"] == true;
        serde_json::from_value(result["plan"].clone()).map_err(err)?
    };
    if ws::clean(dir)? != base || policy(e, path)? != rules || current(e, path)?.2 != revision {
        return Err(stale());
    }
    let steps: usize = plan.phases.iter().map(|p| p.steps.lines().count()).sum();
    let paths: Vec<_> = plan.phases.iter().flat_map(Phase::scope).collect();
    let relevant_suite = |suite: &str| paths.iter().any(|f| relevant(f, suite));
    if !checks.contains(&plan.check.as_str()) && !checks.is_empty() {
        plan.check = checks
            .iter()
            .copied()
            .find(|s| relevant_suite(s))
            .unwrap_or(checks[0])
            .into();
    }
    let baseline = checks.contains(&plan.check.as_str());
    if baseline && steps > 1 {
        plan.control = checks
            .iter()
            .copied()
            .find(|s| *s != plan.check && relevant_suite(s))
            .unwrap_or("")
            .into();
    }
    let mut models = vec![];
    if cli {
        models.push("Codex".to_string())
    }
    let scoped = !paths.is_empty()
        && plan.phases.iter().all(|p| {
            let names = p.scope();
            names.is_empty()
                || author::load(dir, &names)
                    .and_then(|s| author::check_tracking(dir, &s))
                    .is_ok()
        });
    let available = req.budget.saturating_sub(advisors::used(e)?);
    if !req.solo && scoped && baseline {
        for m in ["Claude", "Gemini", "DeepSeek", "Ollama"] {
            if keys.get(m).is_some_and(|k| !k.trim().is_empty()) && (m == "Ollama" || available > 0)
            {
                models.push(m.into())
            }
        }
    }
    if models.is_empty() {
        return Err("Нет доступной модели. Проверьте подключения, файлы и лимит / Check connected models, files and budget".into());
    }
    plan.minutes = (10 + steps as u64 * 10).min(180);
    plan.lead = baseline && cli && steps >= 3;
    if baseline {
        let paid = models
            .iter()
            .any(|m| !matches!(m.as_str(), "Codex" | "Ollama"));
        plan.team = Some(Team {
            models,
            quality: "auto".into(),
            repair: true,
            cap: if paid { available } else { 0 },
        });
    }
    let mut d = Draft {
        project: path.clone(),
        plan,
        base,
        policy: rules,
        previous,
        budget: req.budget,
    };
    let mut fallback = false;
    let quote = match forecast(e, &d, keys) {
        Ok(q) => q,
        Err(_) if cli && d.plan.team.as_ref().is_some_and(|t| t.models.len() > 1) => {
            // A scoped provider may be missing context or have an invalid local configuration.
            // Narrow the proposal, then repeat every preflight before offering it.
            let team = d.plan.team.as_mut().unwrap();
            team.models = vec!["Codex".into()];
            team.cap = 0;
            fallback = true;
            forecast(e, &d, keys)?
        }
        Err(error) => return Err(error),
    };
    let token = binding(&d, &quote, &revision);
    Ok(
        json!({"draft":d,"token":token,"quote":quote,"cached":cached,"replace":replace,"baseline":baseline,"fix_tests":fix_tests(&d.plan),"fallback":fallback}),
    )
}

fn save(e: &Engine, d: Draft, token: &str, keys: &Keys, replace: bool) -> Res<String> {
    let _guard = e.road_lock.try_lock().map_err(|_| "Busy")?;
    let (_lease, _rx) = e.acquire("auto-save")?;
    let (previous, goal, revision) = current(e, &d.project)?;
    if d.previous != previous
        || (!replace && !goal.is_empty())
        || e.dirty.load(std::sync::atomic::Ordering::Acquire)
        || ws::clean(Path::new(&d.project))? != d.base
        || policy(e, &d.project)? != d.policy
        || d.budget > 1_000_000_000
        || binding(&d, &forecast(e, &d, keys)?, &revision) != token
    {
        return Err(stale());
    }
    Ok(store_road(
        e,
        d.project,
        d.plan,
        d.previous,
        None,
        Some((d.base, d.policy)),
    )?
    .id)
}
#[tauri::command]
pub async fn auto_plan(state: State<'_, Engine>, request: Request, keys: Keys) -> Res<Value> {
    let result = propose(&state, request, &keys, providers::executable().is_some()).await;
    state.trace(TestEvent::AutoPlan, result.as_ref().err());
    result
}
#[tauri::command]
pub async fn auto_save(
    state: State<'_, Engine>,
    draft: Draft,
    token: String,
    keys: Keys,
    replace: bool,
) -> Res<String> {
    save(&state, draft, &token, &keys, replace)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup(tmp: &tempfile::TempDir) -> (Engine, Request) {
        let dir = tmp.path().join("repo");
        fs::create_dir(&dir).unwrap();
        ws::init(&dir, true).unwrap();
        mission::tests::price_suite(&dir, false);
        let e = Engine::open(tmp.path().join("db")).unwrap();
        let project = e.register(&dir).unwrap();
        (
            e,
            Request {
                project,
                id: "a".repeat(36),
                goal: "Quality fixture price.js".into(),
                reserve: 20,
                budget: 250000,
                skills: vec![],
                excerpt: String::new(),
                architect: false,
                solo: false,
            },
        )
    }
    fn draft(v: &Value) -> Draft {
        serde_json::from_value(v["draft"].clone()).unwrap()
    }
    fn accept(e: &Engine, v: &Value, k: &Keys, replace: bool) -> Res<String> {
        save(e, draft(v), v["token"].as_str().unwrap(), k, replace)
    }
    #[tokio::test]
    async fn direct_task_is_local_until_approved_then_produces_tested_patch() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, req) = setup(&tmp);
        let path = req.project.clone();
        let k = Keys::new();
        let p = propose(&e, req, &k, true).await.unwrap();
        assert_eq!(p["draft"]["plan"]["check"], "python");
        assert!(p["draft"]["plan"]["design"].is_null());
        assert_eq!(p["quote"]["assignments"][0]["pick"]["model"], "Codex");
        assert!(current(&e, &path).unwrap().0.is_empty());
        assert_eq!(advisors::used(&e).unwrap(), 0);
        let id = accept(&e, &p, &k, false).unwrap();
        assert!(accept(&e, &p, &k, true).is_err());
        let job = run(&e, &id, false, false, None).await.unwrap();
        let j = e.get(&job).unwrap();
        assert!(passed(&j), "{} {}", j.stage, j.error);
        assert!(j.diff.contains("discountPercent / 100"));
        assert_eq!(j.metadata["baseline_passed"], true);
        assert_eq!(ws::clean(Path::new(&path)).unwrap(), j.base);
        assert!(!j.applied);
    }
    #[tokio::test]
    async fn explicitly_requested_failure_repair_retests_the_final_patch() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut req) = setup(&tmp);
        super::super::tests::add_control(Path::new(&req.project));
        req.goal = "Исправь падающий тест скидки в price.js Quality fixture".into();
        let k = Keys::new();
        let p = propose(&e, req, &k, true).await.unwrap();
        assert_eq!(p["fix_tests"], true);
        assert_eq!(p["draft"]["plan"]["check"], "node");
        let id = accept(&e, &p, &k, false).unwrap();
        let job = run(&e, &id, false, false, None).await.unwrap();
        let j = e.get(&job).unwrap();
        assert!(
            passed(&j),
            "{} {} {}",
            j.stage,
            j.error,
            j.metadata["verification"]
        );
        assert_eq!(j.metadata["decisions"][0]["status"], "repair_requested");
        assert_ne!(j.metadata["baseline_passed"], true);
        assert_eq!(j.metadata["gates"][0]["passed"], true);
    }
    #[tokio::test]
    async fn api_only_scope_and_budget_do_not_leak_or_expand() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut req) = setup(&tmp);
        req.goal = "Fix price.js".into();
        let project = req.project.clone();
        let k = Keys::from([("Claude".into(), "hidden-fixture-value".into())]);
        req.budget = 0;
        assert!(propose(&e, req.clone(), &k, false).await.is_err());
        let solo = propose(&e, req.clone(), &k, true).await.unwrap();
        assert_eq!(solo["draft"]["plan"]["team"]["models"], json!(["Codex"]));
        req.budget = 250000;
        let p = propose(&e, req, &k, false).await.unwrap();
        assert_eq!(p["draft"]["plan"]["team"]["models"], json!(["Claude"]));
        assert!(!p.to_string().contains("hidden-fixture-value"));
        assert!(accept(&e, &p, &Keys::new(), false).is_err());
        let id = accept(&e, &p, &k, false).unwrap();
        assert!(!json!(load(&e, &id).unwrap())
            .to_string()
            .contains("hidden-fixture-value"));
        let (key, server) = mission::tests::fixture(false);
        let keys = Keys::from([("Claude".into(), key)]);
        let job = launch(&e, &id, false, false, None, &keys, 250000)
            .await
            .unwrap();
        let j = e.get(&job).unwrap();
        assert!(passed(&j), "{} {}", j.stage, j.error);
        server.join().unwrap();
        assert_eq!(j.metadata["picks"][0]["model"], "Claude");
        assert_eq!(j.project, project);
        assert!(j.cost > 0 && j.cost <= 250000);
    }
    #[tokio::test]
    async fn complex_goal_reuses_read_only_design_and_keeps_acceptance() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut req) = setup(&tmp);
        req.goal = "Apply the percentage".into();
        let k = Keys::new();
        assert!(propose(&e, req.clone(), &k, false).await.is_err());
        let p = propose(&e, req.clone(), &k, true).await.unwrap();
        assert_eq!(p["cached"], false);
        assert!(p["draft"]["plan"]["design"].is_object());
        let hit = propose(&e, req, &k, true).await.unwrap();
        assert_eq!(hit["cached"], true);
        assert_eq!(hit["token"], p["token"]);
        let id = accept(&e, &p, &k, false).unwrap();
        assert!(load(&e, &id).unwrap().final_policy(0).is_some());
    }
    #[tokio::test]
    async fn split_plan_selects_secondary_suite_and_lead_and_can_narrow_access() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut req) = setup(&tmp);
        super::super::tests::add_control(Path::new(&req.project));
        req.goal = "Automatic split fixture. Apply the percentage".into();
        let keys = Keys::from([("Claude".into(), "hidden-fixture-value".into())]);
        let p = propose(&e, req.clone(), &keys, true).await.unwrap();
        let plan = &p["draft"]["plan"];
        assert_eq!(plan["team"]["models"], json!(["Codex", "Claude"]));
        assert_eq!(plan["control"], "node");
        assert_eq!(plan["lead"], true);
        assert_eq!(plan["phases"][1]["after"], json!([1]));
        assert_eq!(p["quote"]["assignments"].as_array().unwrap().len(), 3);
        req.solo = true;
        let solo = propose(&e, req, &keys, true).await.unwrap();
        assert_eq!(solo["cached"], true);
        assert_eq!(solo["draft"]["plan"]["team"]["models"], json!(["Codex"]));
        assert_eq!(solo["quote"]["estimate"], 0);
    }
    #[tokio::test]
    async fn auto_never_overwrites_active_cycle_or_spends_quota_on_it() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut req) = setup(&tmp);
        let k = Keys::new();
        let p = propose(&e, req.clone(), &k, true).await.unwrap();
        let d = draft(&p);
        let batch = serde_json::from_value(
            json!({"ids":[1],"base":d.base,"policy":d.policy,"regression":false,"retired":false}),
        )
        .unwrap();
        let road = store_road(&e, d.project, d.plan, d.previous, Some(batch), None).unwrap();
        req.goal = "Apply the percentage".into();
        let msg = propose(&e, req, &k, true).await.unwrap_err();
        assert!(msg.contains("Цикл проекта"));
        assert!(accept(&e, &p, &k, true).is_err());
        assert!(load(&e, &road.id).unwrap().batch.is_some());
        assert_eq!(
            e.db.lock()
                .unwrap()
                .query_row("SELECT count(*) FROM designs", [], |row| row
                    .get::<_, usize>(0))
                .unwrap(),
            0
        );
    }
    #[tokio::test]
    async fn change_of_plan_or_project_requires_new_preview() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, req) = setup(&tmp);
        let k = Keys::new();
        let p = propose(&e, req.clone(), &k, true).await.unwrap();
        let mut modified = p.clone();
        modified["draft"]["plan"]["phases"][0]["steps"] = json!("another task");
        assert!(accept(&e, &modified, &k, false).is_err());
        let first = accept(&e, &p, &k, false).unwrap();
        let next = propose(&e, req.clone(), &k, true).await.unwrap();
        assert!(accept(&e, &next, &k, false).is_err());
        assert_eq!(current(&e, &req.project).unwrap().0, first);
        let second = accept(&e, &next, &k, true).unwrap();
        let latest = propose(&e, req.clone(), &k, true).await.unwrap();
        super::super::tests::add_control(Path::new(&req.project));
        assert!(accept(&e, &latest, &k, true).is_err());
        assert!(run(&e, &second, false, false, None).await.is_err());
        assert!(progress(&e, &second).unwrap().is_empty());
    }
    #[test]
    fn shortcut_requires_one_explicit_path_and_no_context_overrides() {
        let tmp = tempfile::tempdir().unwrap();
        let (_, mut req) = setup(&tmp);
        let files = BTreeSet::from(["price.js", "nested/price.js", "other.py"]);
        let checks = ["python", "node"];
        assert_eq!(direct(&req, &files, &checks).unwrap().check, "node");
        for goal in [
            "Fix price.js and other.py",
            "Fix price.js and new.rs",
            "Fix price.js\nReview it",
            "Fix module",
            "Fix nested/missing.js",
        ] {
            req.goal = goal.into();
            assert!(direct(&req, &files, &checks).is_none());
        }
        req.goal = "Fix price.js".into();
        req.skills = vec!["style".into()];
        assert!(direct(&req, &files, &checks).is_none());
    }
    #[test]
    fn discovers_real_root_commands_without_executing_scripts() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let files = BTreeSet::from(["package.json", "src/price.test.js", "Cargo.toml"]);
        fs::write(
            dir.join("package.json"),
            r#"{"scripts":{"test":"echo no test specified"}}"#,
        )
        .unwrap();
        assert_eq!(suites(dir, &files), ["cargo", "node"]);
        fs::write(
            dir.join("package.json"),
            r#"{"scripts":{"test":"node --test"}}"#,
        )
        .unwrap();
        assert_eq!(suites(dir, &files), ["cargo", "npm"]);
        assert!(suites(
            dir,
            &BTreeSet::from(["nested/package.json", "src/index.js"])
        )
        .is_empty());
    }
}
