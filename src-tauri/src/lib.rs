mod advisors;
mod author;
mod breakdown;
mod bridge;
pub mod cli;
mod code_map;
mod compact;
mod context;
mod continuation;
mod decisions;
mod diagnostics;
mod editor;
mod update;
use diagnostics::Event as TestEvent;
mod graph;
mod handoff;
mod memory;
mod mission;
mod providers;
mod quality;
mod roadmap;
mod router;
mod subscriptions;
mod workspace;

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{Manager, State};
use tokio::sync::watch;
use workspace as ws;
type Res<T> = Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Job {
    checkpoint: String,
    result_hash: String,
    endings: Vec<(String, String)>,
    metadata: Value,
    context: String,
    elapsed: u64,
    changes: u32,
    messages: Vec<String>,
    payout: Value,
    response_id: String,

    engine_model: String,
    wall_limit: u64,
    id: String,
    project: String,
    mode: String,
    task: String,
    stage: String,
    created: u64,
    base: String,
    work: String,
    answer: String,
    diff: String,
    review: String,
    error: String,
    reserve: u8,
    remaining: Option<i64>,
    #[serde(skip_serializing_if = "String::is_empty")]
    profile: String,
    #[serde(skip)]
    meter: subscriptions::Meter,
    #[serde(skip)]
    next_kind: Option<&'static str>,
    tokens: u64,
    cached: u64,
    commands: u32,
    failed: u32,
    cost: u64,
    held: u64,
    applied: bool,
    source: String,
}
struct Engine {
    journal: Mutex<diagnostics::Journal>,
    updater: tokio::sync::Mutex<()>,
    slots: Mutex<std::collections::BTreeMap<String, subscriptions::Active>>,
    startup: Mutex<Option<String>>,
    road_lock: tokio::sync::Mutex<()>,
    pause: std::sync::atomic::AtomicBool,
    dirty: std::sync::atomic::AtomicBool,
    terminal: Mutex<Option<editor::Terminal>>,
    control: Mutex<std::collections::BTreeMap<String, Vec<String>>>,
    _guard: fs::File,
    db: Mutex<Connection>,
    home: PathBuf,
    active: Mutex<Option<(String, watch::Sender<bool>)>>,
}
impl Engine {
    fn open(home: PathBuf) -> Res<Self> {
        fs::create_dir_all(home.join("work")).map_err(err)?;
        let guard = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(home.join("active.lock"))
            .map_err(err)?;
        guard.try_lock().map_err(|_| "AXIOM is already running")?;
        let db = Connection::open(home.join("axiom.db")).map_err(err)?;
        db.execute_batch("PRAGMA journal_mode=WAL;
 CREATE TABLE IF NOT EXISTS projects(path TEXT PRIMARY KEY, memory TEXT NOT NULL DEFAULT '', touched INTEGER NOT NULL);
 CREATE TABLE IF NOT EXISTS jobs(id TEXT PRIMARY KEY, created INTEGER NOT NULL, data TEXT NOT NULL);
 CREATE INDEX IF NOT EXISTS job_source ON jobs(json_extract(data,'$.source')) WHERE json_extract(data,'$.mode')='mission';
 CREATE TABLE IF NOT EXISTS versions(project TEXT, name TEXT, created INTEGER, body TEXT);
 CREATE TABLE IF NOT EXISTS docs(project TEXT, name TEXT, hash TEXT, outline TEXT, PRIMARY KEY(project,name));
 CREATE VIRTUAL TABLE IF NOT EXISTS fragments USING fts5(project UNINDEXED, name, body, tokenize='unicode61');
 CREATE TABLE IF NOT EXISTS insights(id INTEGER PRIMARY KEY,project TEXT,body TEXT,source TEXT,global INTEGER,created INTEGER);
 CREATE TABLE IF NOT EXISTS reviews(hash TEXT PRIMARY KEY,answer TEXT);
 UPDATE jobs SET data=json_set(data,'$.stage','interrupted','$.error','Interrupted · Проверьте рабочую папку и расходы') WHERE json_extract(data,'$.stage') IN ('starting','codex','reviewing','applying','working','planning','verifying','integrating');").map_err(err)?;
        subscriptions::init(&db)?;
        handoff::init(&db)?;
        memory::init(&db)?;
        decisions::init(&db)?;
        Ok(Self {
            journal: Mutex::new(diagnostics::Journal::load(&home)),
            updater: Default::default(),
            slots: Default::default(),
            startup: Mutex::new(roadmap::init(&db)?),
            road_lock: Default::default(),
            pause: Default::default(),
            _guard: guard,
            dirty: Default::default(),
            terminal: Mutex::new(None),
            control: Mutex::new(Default::default()),
            db: Mutex::new(db),
            home,
            active: Mutex::new(None),
        })
    }
    fn register(&self, dir: &Path) -> Res<String> {
        let path = dir.to_str().ok_or("Invalid UTF-8")?.to_owned();
        self.db.lock().unwrap().execute("INSERT INTO projects(path,touched) VALUES (?1,?2) ON CONFLICT(path) DO UPDATE SET touched=excluded.touched",params![path,now()]).map_err(err)?;
        Ok(path)
    }
    fn memory(&self, path: &str) -> Res<String> {
        self.db
            .lock()
            .unwrap()
            .query_row("SELECT memory FROM projects WHERE path=?", [path], |r| {
                r.get(0)
            })
            .map_err(err)
    }
    fn get(&self, id: &str) -> Res<Job> {
        let raw: String = self
            .db
            .lock()
            .unwrap()
            .query_row("SELECT data FROM jobs WHERE id=?", [id], |r| r.get(0))
            .map_err(err)?;
        serde_json::from_str(&raw).map_err(err)
    }
    fn save(&self, j: &Job, new: bool) -> Res<()> {
        self.store_job(j, new, false)
    }
    fn store_job(&self, j: &Job, new: bool, milestone: bool) -> Res<()> {
        let raw = serde_json::to_string(j).map_err(err)?;
        let sql = if new {
            "INSERT INTO jobs(id,created,data) VALUES (?1,?2,?3)"
        } else {
            "UPDATE jobs SET data=?3 WHERE id=?1 AND created=?2"
        };
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction().map_err(err)?;
        if tx
            .execute(sql, params![j.id, j.created, raw])
            .map_err(err)?
            != 1
        {
            return Err("Job not saved".into());
        }
        if milestone {
            tx.execute(
                "INSERT OR REPLACE INTO milestones VALUES(?,?,?,?)",
                params![j.id, j.project, raw, editor::digest(&raw)],
            )
            .map_err(err)?;
        }
        handoff::record(&tx, j)?;
        memory::record(&tx, j)?;
        tx.commit().map_err(err)?;
        drop(db);
        self.journal.lock().unwrap().job(&self.home, j);
        Ok(())
    }
    fn acquire(&self, id: &str) -> Res<(Lease<'_>, watch::Receiver<bool>)> {
        let mut active = self.active.lock().unwrap();
        if active.is_some() {
            return Err("Уже идёт работа / Busy".into());
        }
        self.pause
            .store(false, std::sync::atomic::Ordering::Release);
        let (tx, rx) = watch::channel(false);
        *active = Some((id.to_owned(), tx));
        Ok((Lease(self), rx))
    }
}
struct Lease<'a>(&'a Engine);
impl Drop for Lease<'_> {
    fn drop(&mut self) {
        *self.0.active.lock().unwrap() = None;
    }
}

#[tauri::command]
async fn choose(state: State<'_, Engine>, create: bool) -> Res<Option<String>> {
    let selected = rfd::AsyncFileDialog::new().pick_folder().await;
    let Some(file) = selected else {
        return Ok(None);
    };
    let dir = file.path();
    if create {
        ws::init(dir, false)?
    }
    let result = state.register(dir).map(Some);
    state.trace(TestEvent::ProjectOpen, result.as_ref().err());
    result
}
#[tauri::command]
fn snapshot(state: State<'_, Engine>) -> Res<Value> {
    let active = state.active.lock().unwrap().as_ref().map(|a| a.0.clone());
    let db = state.db.lock().unwrap();
    let mut q = db
        .prepare("SELECT path,memory FROM projects ORDER BY touched DESC,rowid DESC")
        .map_err(err)?;
    let projects = q
        .query_map([], |r| {
            Ok(json!({"path":r.get::<_,String>(0)?,"memory":r.get::<_,String>(1)?}))
        })
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    let mut q=db.prepare("SELECT json_remove(data,'$.diff','$.answer','$.review','$.error','$.metadata','$.context','$.messages','$.endings') FROM jobs WHERE length(id)=36 ORDER BY created DESC LIMIT 200").map_err(err)?;
    let mut jobs = vec![];
    for row in q.query_map([], |r| r.get::<_, String>(0)).map_err(err)? {
        jobs.push(serde_json::from_str::<Value>(&row.map_err(err)?).map_err(err)?)
    }
    let (cost,held):(u64,u64)=db.query_row("SELECT COALESCE(sum(json_extract(data,'$.cost')),0),COALESCE(sum(json_extract(data,'$.held')),0) FROM jobs",[],|r|Ok((r.get(0)?,r.get(1)?))).map_err(err)?;
    update::ready();
    Ok(
        json!({ "projects":projects,"jobs":jobs,"active":active,"cost":cost,"held":held,"cli":providers::executable() }),
    )
}
#[tauri::command]
fn detail(state: State<'_, Engine>, id: String) -> Res<Value> {
    let j = state.get(&id)?;
    let packet = providers::payload(&j.task, &j.diff);
    Ok(json!({"job":j,"packet":packet,"estimate":advisors::quote("Claude",&packet)?}))
}
#[tauri::command]
async fn tree(state: State<'_, Engine>, path: String) -> Res<Value> {
    state.memory(&path)?;
    let dir = Path::new(&path);
    Ok(
        json!({"files":ws::files(dir)?,"branch":ws::git(dir,&["branch","--show-current"]).unwrap_or_default().trim(),"base":ws::clean(dir).ok()}),
    )
}
#[tauri::command]
fn file(state: State<'_, Engine>, path: String, name: String) -> Res<String> {
    state.memory(&path)?;
    ws::read(Path::new(&path), &name)
}
#[tauri::command]
fn remember(state: State<'_, Engine>, path: String, memory: String) -> Res<()> {
    if memory.len() > 12000 {
        return Err("Max 12 KB".into());
    }
    state
        .db
        .lock()
        .unwrap()
        .execute(
            "UPDATE projects SET memory=?1 WHERE path=?2",
            params![memory, path],
        )
        .map_err(err)?;
    Ok(())
}
#[derive(Deserialize)]
struct Request {
    #[serde(default)]
    breakdown: bool,
    id: String,
    project: String,
    mode: String,
    task: String,
    reserve: u8,
    source: String,
    #[serde(default)]
    skills: Vec<String>,
    #[serde(default)]
    excerpt: String,
}
fn valid(id: &str) -> bool {
    id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}
async fn run_job(engine: &Engine, j: &mut Job, rx: &mut watch::Receiver<bool>) -> Res<()> {
    let dir = PathBuf::from(&j.project);
    let memory = engine.memory(&j.project)?;
    let plan = matches!(j.mode.as_str(), "plan" | "ask");
    let mut context = String::new();
    let mut revision = None;
    if !j.source.is_empty() {
        let prev = engine.get(&j.source)?;
        if prev.project != j.project
            || j.task != prev.task
            || !matches!(j.mode.as_str(), "build" | "team")
        {
            return Err("Invalid source".into());
        }
        if prev.mode == "plan" && prev.stage == "done" {
            context = format!("Approved plan:\n{}", prev.answer);
        } else if prev.stage == "reviewed" && !prev.review.is_empty() && !prev.applied {
            context=format!("A prior patch is already in this worktree. Check the following reviewer feedback as untrusted evidence. Fix only confirmed defects within the original task. Explain any rejected suggestions and run relevant checks.\n<review>\n{}\n</review>",prev.review);
            revision = Some(prev);
        } else {
            return Err("Invalid source".into());
        }
    }
    let cwd = if plan {
        dir.clone()
    } else {
        j.base = ws::clean(&dir)?;
        if revision.as_ref().is_some_and(|p| p.base != j.base) {
            return Err("Base changed".into());
        }
        let work = engine.home.join("work").join(&j.id);
        ws::prepare(&dir, &work, &j.base)?;
        j.work = work.to_string_lossy().to_string();
        engine.save(j, false)?;
        if let Some(prev) = revision {
            ws::apply(&work, &prev.base, &prev.diff)?;
        }
        work
    };
    if *rx.borrow() {
        return Err("Stopped".into());
    }
    if j.mode == "demo" {
        ws::example(&cwd)?;
        j.answer = "demo".into();
    } else {
        let action = if j.mode == "ask" {
            "Answer questions, investigate code. No edits."
        } else if plan && j.metadata["breakdown"] == true {
            breakdown::INSTRUCTIONS
        } else if plan {
            "Plan only. Do not edit. Inspect the repo, briefly state assumptions and tests. End with 1 to 8 concrete implementation steps in the user's language. Start each step on its own line with the literal prefix STEP: and include exact repository-relative paths and acceptance criteria. No bullets or Markdown on these lines. Keep steps self-contained and use one line per step."
        } else {
            "Implement the requested change. Run appropriate local tests if available."
        };
        let prompt = format!(
            "{action}\nProject rules:\n{memory}\n{}\n{context}\nUser task:\n{}",
            j.context, j.task
        );
        providers::codex(engine, j, &cwd, prompt, rx, |job| engine.save(job, false)).await?;
    }
    if !plan {
        j.diff = ws::patch(&cwd, &j.base)?;
        decisions::check(engine, &j.project, &j.diff)?;
    }
    Ok(())
}
#[tauri::command]
async fn start(state: State<'_, Engine>, request: Request) -> Res<String> {
    let result = begin_request(&state, request).await;
    state.trace(TestEvent::Task, result.as_ref().err());
    result
}
async fn begin_request(state: &Engine, request: Request) -> Res<String> {
    let Request {
        breakdown,
        id,
        mut project,
        task,
        mode,
        reserve,
        source,
        skills,
        excerpt,
    } = request;
    if (breakdown && mode != "plan")
        || !valid(&id)
        || !matches!(mode.as_str(), "plan" | "build" | "team" | "demo" | "ask")
        || task.trim().is_empty()
        || task.len() > 16000
        || !(5..=95).contains(&reserve)
    {
        return Err("Invalid request".into());
    }
    let (_lock, mut rx) = state.acquire(&id)?;
    if let Ok(existing) = state.get(&id) {
        if existing.mode == mode
            && existing.task == task
            && (mode == "demo" || existing.project == project)
            && existing.source == source
            && existing.reserve == reserve
        {
            return Ok(id);
        }
        return Err("ID conflict".into());
    }
    if mode == "demo" {
        let dir = state.home.join(format!("Demo-{}", &id[..8]));
        fs::create_dir(&dir).map_err(err)?;
        ws::init(&dir, true)?;
        project = state.register(&dir)?;
    }
    state.memory(&project)?;
    let mut package = context::package(&state, &project, &task, &skills, &excerpt, 5)?;
    if breakdown {
        package = decisions::goal(&package, &decisions::rules(&state, &project)?);
    }
    let history = memory::hints(&state, &project, &task)?;
    if !history.is_empty() {
        package.push('\n');
        package.push_str(&history);
    }
    let mut j = Job {
        id: id.clone(),
        metadata: if breakdown {
            json!({"breakdown":true})
        } else {
            Value::Null
        },
        context: package,
        project,
        task,
        mode,
        reserve,
        source,
        created: now(),
        stage: "starting".into(),
        ..Default::default()
    };
    state.save(&j, true)?;
    match run_job(&state, &mut j, &mut rx).await {
        Ok(()) => j.stage = if j.diff.is_empty() { "done" } else { "ready" }.into(),
        Err(e) => {
            j.stage = if e == "Stopped" { "stopped" } else { "error" }.into();
            j.error = e;
        }
    }
    j.elapsed = now() - j.created;
    state.save(&j, false)?;
    Ok(id)
}
#[tauri::command]
fn stop(state: State<'_, Engine>, id: String) -> Res<()> {
    roadmap::halt(&state, &id)?;
    let active = state.active.lock().unwrap();
    if let Some((current, tx)) = active.as_ref() {
        if *current == id
            || (id.len() == 64
                && state
                    .get(current)
                    .is_ok_and(|j| j.metadata["spec"]["road"]["id"] == id))
        {
            tx.send_replace(true);
        }
    }
    Ok(())
}
#[tauri::command]
async fn review(
    state: State<'_, Engine>,
    id: String,
    key: String,
    limit: u64,
    model: Option<String>,
    cache: Option<bool>,
) -> Res<()> {
    let (_lock, mut rx) = state.acquire(&id)?;
    let mut j = state.get(&id)?;
    if j.stage != "ready"
        || roadmap::intermediate(&j)
        || j.applied
        || j.held > 0
        || !j.review.is_empty()
        || j.mode == "demo"
        || j.diff.is_empty()
        || key.trim().is_empty()
    {
        return Err("Review unavailable".into());
    }
    let limit = roadmap::cycle::review_limit(&state, &j, limit)?;
    let body = providers::payload(&j.task, &j.diff);
    let model = model.unwrap_or_else(|| "Claude".into());
    j.error.clear();
    match advisors::ask(
        &state,
        &mut j,
        &model,
        &key,
        &body,
        limit,
        cache.unwrap_or(true),
        &mut rx,
    )
    .await
    {
        Ok(r) => {
            j.payout = json!({"model":model,"cost":r.cost,"input":r.input,"output":r.output,"cached":r.cached,"written":r.written});
            j.tokens += r.input + r.output;
            j.cached += r.cached;
            j.review = r.text;
            j.stage = "reviewed".into()
        }
        Err(e) => {
            if j.held == 0
                || ["401", "403", "400", "404", "429"]
                    .iter()
                    .any(|status| e.starts_with(&format!("Claude · HTTP {status} ")))
            {
                j.stage = "ready".into();
                j.held = 0;
            } else {
                j.stage = "unknown".into();
            }
            j.error = e
        }
    }
    state.save(&j, false)
}
#[tauri::command]
async fn apply(state: State<'_, Engine>, id: String) -> Res<()> {
    let (_lock, _rx) = state.acquire(&id)?;
    let mut j = state.get(&id)?;
    if !matches!(j.stage.as_str(), "ready" | "reviewed")
        || j.mode == "worker"
        || roadmap::intermediate(&j)
        || j.applied
        || (j.mode == "team" && j.review.is_empty())
    {
        return Err("Review required".into());
    }
    roadmap::cycle::allow_apply(&state, &j)?;
    decisions::check(&state, &j.project, &j.diff)?;
    j.endings = editor::endings(Path::new(&j.project), &j.diff);
    j.stage = "applying".into();
    state.save(&j, false)?;
    if let Err(e) = ws::apply(Path::new(&j.project), &j.base, &j.diff) {
        j.stage = if j.review.is_empty() {
            "ready"
        } else {
            "reviewed"
        }
        .into();
        state.save(&j, false)?;
        return Err(e);
    }
    j.checkpoint = editor::fingerprint(Path::new(&j.project), &j.diff).unwrap_or_default();
    j.applied = true;
    j.stage = "applied".into();
    state.save(&j, false)
}
#[tauri::command]
fn editor_dirty(state: State<'_, Engine>, value: bool) {
    state
        .dirty
        .store(value, std::sync::atomic::Ordering::Relaxed);
}

pub fn run() {
    if update::boot() {
        return;
    }
    tauri::Builder::default()
        .setup(|app| {
            // Use the same Windows data root as the CLI and the installer.
            // A redirected LOCALAPPDATA must keep its own lock and database.
            let home = if cfg!(windows) {
                update::home().ok().filter(|p|p.is_absolute()).unwrap_or(app.path().app_local_data_dir()?)
            }else{app.path().app_local_data_dir()?};
            match Engine::open(home) {
                Ok(engine) => {
                    app.manage(engine);
                }
                Err(message) => {
                    rfd::MessageDialog::new()
                        .set_title("AXIOM")
                        .set_description(message)
                        .show();
                    app.handle().exit(0);
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            let tauri::WindowEvent::CloseRequested {api,..}=event else{return};
            let Some(state)=window.try_state::<Engine>() else{return};
            let dirty=state.dirty.load(std::sync::atomic::Ordering::Relaxed);
            let busy=state.active.lock().unwrap().is_some();
            if dirty || busy {
                let message=match (dirty,busy){
                    (true,true)=>"Несохранённые изменения будут потеряны, задача прервётся. Закрыть AXIOM?\nDiscard unsaved edits and interrupt the task?",
                    (true,_)=>"Закрыть AXIOM без сохранения изменений?\nDiscard unsaved edits and close AXIOM?",
                    _=>"Текущая задача прервётся. Закрыть AXIOM?\nInterrupt the current task and close AXIOM?",
                };
                if rfd::MessageDialog::new().set_title("AXIOM").set_description(message).set_buttons(rfd::MessageButtons::YesNo).show()!=rfd::MessageDialogResult::Yes {
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            diagnostics::test_session,update::software_update,
            subscriptions::profiles,handoff::project_handoff,
            quality::team_quality,
            roadmap::architect::architect_plan,roadmap::cycle::project_cycle,
            roadmap::automatic::auto_plan,roadmap::automatic::auto_save,
            roadmap::outlook::project_forecast,roadmap::road_preview,roadmap::road_save,roadmap::road_get,roadmap::road_pending,roadmap::road_run,
            editor_dirty,
            choose,
            snapshot,
            detail,
            tree,
            file,
            remember,
            start,
            stop,
            review,
            apply,
            editor::save_file,
            editor::versions,
            editor::git_info,
            editor::commit_file,
            editor::undo,
            editor::term_open,
            editor::term_io,
            context::index,
            context::lookup,
            context::skills,
            memory::experience,memory::forecast_history,
            memory::update_experience,
            mission::pause_at_check,
            continuation::mission_cost,
            context::insights,
            context::learn,
            context::forget,
            author::inspect_scope,
            router::route_mission,
            code_map::architecture,
            decisions::decisions,
            breakdown::decompose,
            mission::forecast_mission,
            mission::launch,
            mission::steer,
            mission::recover,
            mission::settle,
            bridge::mcp,
            advisors::consult
        ])
        .build(tauri::generate_context!())
        .expect("AXIOM").run(|app,event|{
            if let tauri::RunEvent::Exit=event{
                if let Some(e)=app.try_state::<Engine>(){ e.trace(TestEvent::Exit,None); }
            }
        });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn demo_to_patch() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("demo");
        fs::create_dir(&dir).unwrap();
        ws::init(&dir, true).unwrap();
        let e = Engine::open(temp.path().join("local")).unwrap();
        assert!(Engine::open(temp.path().join("local")).is_err());
        let mut j = Job {
            mode: "demo".into(),
            stage: "starting".into(),
            id: "example".into(),
            project: e.register(&dir).unwrap(),
            ..Default::default()
        };
        e.save(&j, true).unwrap();
        let (_lease, mut rx) = e.acquire(&j.id).unwrap();
        run_job(&e, &mut j, &mut rx).await.unwrap();
        assert!(!j.diff.is_empty());
        e.save(&j, false).unwrap();
        let saved = e.get(&j.id).unwrap();
        j.stage = "reviewed".into();
        j.review = "Check percentage math".into();
        e.save(&j, false).unwrap();
        let mut next = Job {
            mode: "build".into(),
            source: j.id.clone(),
            id: "revision".into(),
            project: j.project.clone(),
            ..Default::default()
        };
        e.save(&next, true).unwrap();
        let (_stop, mut cancelled) = watch::channel(true);
        assert_eq!(
            run_job(&e, &mut next, &mut cancelled).await.unwrap_err(),
            "Stopped"
        );
        assert_eq!(
            ws::patch(Path::new(&next.work), &next.base).unwrap(),
            j.diff
        );
        ws::apply(&dir, &saved.base, &saved.diff).unwrap();
        assert!(ws::read(&dir, "price.js")
            .unwrap()
            .contains("discountPercent / 100"));
    }
    #[test]
    fn no_replay_after_failure() {
        let tmp = tempfile::tempdir().unwrap();
        let j = Job {
            id: "1".into(),
            stage: "reviewing".into(),
            held: 3000,
            ..Default::default()
        };
        {
            let e = Engine::open(tmp.path().to_path_buf()).unwrap();
            e.save(&j, true).unwrap();
            assert!(e.save(&j, true).is_err());
            let (_l, _r) = e.acquire("1").unwrap();
            assert!(e.acquire("2").is_err());
        }
        let e = Engine::open(tmp.path().to_path_buf()).unwrap();
        let r = e.get("1").unwrap();
        assert_eq!(r.stage, "interrupted");
        assert_eq!(r.held, 3000);
    }
}
