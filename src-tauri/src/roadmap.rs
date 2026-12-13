//! A project has one current roadmap. Mission jobs are the durable cursor:
//! a crash after a passing gate must never enqueue the same work again.
use super::*;
use rusqlite::OptionalExtension;

#[derive(Clone, Serialize, Deserialize)]
pub struct Phase {
    title: String,
    steps: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Plan {
    goal: String,
    phases: Vec<Phase>,
    check: String,
    minutes: u64,
    reserve: u8,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Road {
    id: String,
    project: String,
    plan: Plan,
    base: String,
    policy: String,
    deadline: u64,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Link {
    pub id: String,
    pub index: usize,
    pub count: usize,
    pub prior: String,
    pub base: String,
    pub policy: String,
    pub deadline: u64,
    pub inherited: String,
}
impl Plan {
    fn validate(&self) -> Res<()> {
        if !(2..=12).contains(&self.phases.len())
            || self.goal.trim().is_empty()
            || self.goal.len() > 4000
            || !(1..=480).contains(&self.minutes)
            || !(5..=95).contains(&self.reserve)
            || !matches!(
                self.check.as_str(),
                "git" | "cargo" | "npm" | "python" | "node"
            )
        {
            return Err("Проверьте цель, лимиты и число миссий / Invalid roadmap".into());
        }
        let mut count = 0;
        for phase in &self.phases {
            if phase.title.trim().is_empty() || phase.title.len() > 300 || phase.steps.len() > 48000
            {
                return Err("Проверьте название и шаги / Invalid mission".into());
            }
            count += mission::waves(&phase.steps, false)?.len();
        }
        if count > 60 {
            return Err("Не более 60 шагов на карту / Maximum 60 steps".into());
        }
        Ok(())
    }
}
pub fn init(db: &Connection) -> Res<Option<String>> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS roads(id TEXT PRIMARY KEY,project TEXT UNIQUE NOT NULL,data TEXT NOT NULL, armed INTEGER NOT NULL DEFAULT 0, halted INTEGER NOT NULL DEFAULT 0);
    CREATE INDEX IF NOT EXISTS job_road ON jobs(json_extract(data,'$.metadata.spec.road.id')) WHERE json_extract(data,'$.mode')='mission';").map_err(err)?;
    db.query_row(
        "SELECT id FROM roads WHERE armed=1 AND halted=0 LIMIT 1",
        [],
        |r| r.get(0),
    )
    .optional()
    .map_err(err)
}
fn load(e: &Engine, id: &str) -> Res<Road> {
    let s: String =
        e.db.lock()
            .unwrap()
            .query_row("SELECT data FROM roads WHERE id=?", [id], |r| r.get(0))
            .map_err(err)?;
    serde_json::from_str(&s).map_err(err)
}
fn keep(e: &Engine, project: String, plan: Plan, previous: String) -> Res<Road> {
    let _guard = e.road_lock.try_lock().map_err(|_| "Busy")?;
    e.memory(&project)?;
    plan.validate()?;
    let id = editor::digest(format!("{project}:{}:{previous}:{}", now(), json!(plan)));
    let road = Road {
        id,
        project,
        plan,
        base: String::new(),
        policy: String::new(),
        deadline: 0,
    };
    let n=e.db.lock().unwrap().execute("INSERT INTO roads(id,project,data) VALUES(?,?,?) ON CONFLICT(project) DO UPDATE SET id=excluded.id,data=excluded.data,armed=0,halted=0 WHERE roads.id=?",params![road.id,road.project,json!(road).to_string(),previous]).map_err(err)?;
    if n != 1 {
        return Err("Карта изменилась / Reload roadmap".into());
    }
    Ok(road)
}
#[tauri::command]
pub fn road_save(
    state: State<'_, Engine>,
    project: String,
    plan: Plan,
    previous: String,
) -> Res<Road> {
    keep(&state, project, plan, previous)
}
#[derive(Serialize)]
struct Record {
    id: String,
    index: usize,
    stage: String,
    error: String,
    verified: usize,
}
fn progress(e: &Engine, id: &str) -> Res<Vec<Record>> {
    let db = e.db.lock().unwrap();
    let mut stmt=db.prepare("SELECT id,json_extract(data,'$.metadata.spec.road.index'),json_extract(data,'$.stage'),json_extract(data,'$.error'),json_extract(data,'$.metadata.verified') FROM jobs WHERE json_extract(data,'$.mode')='mission' AND json_extract(data,'$.metadata.spec.road.id')=? ORDER BY rowid").map_err(err)?;
    let rows = stmt
        .query_map([id], |r| {
            Ok(Record {
                id: r.get(0)?,
                index: r.get(1)?,
                stage: r.get(2)?,
                error: r.get(3)?,
                verified: r.get(4)?,
            })
        })
        .map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}
#[tauri::command]
pub fn road_get(state: State<'_, Engine>, project: String) -> Res<Value> {
    let id: Option<String> = state
        .db
        .lock()
        .unwrap()
        .query_row("SELECT id FROM roads WHERE project=?", [project], |r| {
            r.get(0)
        })
        .optional()
        .map_err(err)?;
    let Some(id) = id else { return Ok(Value::Null) };
    Ok(json!({"road":load(&state,&id)?,"jobs":progress(&state,&id)?}))
}
#[tauri::command]
pub fn road_pending(state: State<'_, Engine>) -> Res<Value> {
    let Some(id) = state.startup.lock().unwrap().take() else {
        return Ok(Value::Null);
    };
    let r = load(&state, &id)?;
    Ok(json!({"id":id,"project":r.project}))
}
pub fn policy(e: &Engine, path: &str) -> Res<String> {
    Ok(editor::digest(
        json!([e.memory(path)?, decisions::rules(e, path)?]).to_string(),
    ))
}
pub fn passed(j: &Job) -> bool {
    j.mode == "mission"
        && matches!(j.stage.as_str(), "ready" | "reviewed")
        && !j.applied
        && j.held == 0
        && !j.diff.is_empty()
        && j.metadata["approved"] == true
        && j.metadata["verified"] == j.metadata["cursor"]
}
pub fn intermediate(j: &Job) -> bool {
    let link = &j.metadata["spec"]["road"];
    !link.is_null()
        && link["index"].as_u64().and_then(|i| i.checked_add(1)) != link["count"].as_u64()
}
pub fn disarm(e: &Engine, id: &str) -> Res<()> {
    e.db.lock().unwrap().execute("UPDATE roads SET armed=0 WHERE id=(SELECT json_extract(data,'$.metadata.spec.road.id') FROM jobs WHERE id=?)",[id]).map_err(err)?;
    Ok(())
}
pub fn halt(e: &Engine, id: &str) -> Res<()> {
    e.db.lock().unwrap().execute("UPDATE roads SET armed=0,halted=1 WHERE id=? OR id=(SELECT json_extract(data,'$.metadata.spec.road.id') FROM jobs WHERE id=?)",[id,id]).map_err(err)?;
    Ok(())
}
pub fn allowed(e: &Engine, link: &Link) -> Res<()> {
    let running: bool =
        e.db.lock()
            .unwrap()
            .query_row("SELECT halted=0 FROM roads WHERE id=?", [&link.id], |r| {
                r.get(0)
            })
            .map_err(err)?;
    if !running {
        return Err("Stopped".into());
    }
    if now() >= link.deadline {
        return Err("Время карты истекло / Roadmap deadline reached".into());
    }
    Ok(())
}

impl Road {
    fn prepare(&mut self, e: &Engine, auto: bool, arm: bool) -> Res<()> {
        self.plan.validate()?;
        let base = ws::clean(Path::new(&self.project))?;
        let policy = policy(e, &self.project)?;
        if self.base.is_empty() && !auto {
            self.base = base;
            self.policy = policy;
        } else if self.base != base || self.policy != policy {
            return Err(
                "Изменились HEAD, память или решения проекта. Проверьте карту / Project changed"
                    .into(),
            );
        }
        if auto {
            if self.deadline <= now() {
                return Err("Срок карты истёк. Продолжите вручную / Roadmap expired".into());
            }
        } else {
            self.deadline = now() + self.plan.minutes * 60000;
        }
        let mut db = e.db.lock().unwrap();
        let tx = db.transaction().map_err(err)?;
        if !auto {
            tx.execute("UPDATE roads SET armed=0 WHERE armed=1", [])
                .map_err(err)?;
        }
        let n=tx.execute("UPDATE roads SET data=?,armed=?,halted=0 WHERE id=? AND (?=0 OR (armed=1 AND halted=0))",params![json!(self).to_string(),arm && !auto,self.id,auto]).map_err(err)?;
        if n != 1 {
            return Err("Автозапуск отключён / Not armed".into());
        }
        tx.commit().map_err(err)
    }
    fn next(&self, e: &Engine, auto: bool) -> Res<Option<mission::Spec>> {
        let history = progress(e, &self.id)?;
        let mut index = 0;
        let mut prior = String::new();
        let mut origin = String::new();
        let mut inherited = String::new();
        if let Some(record) = history.last() {
            let j = e.get(&record.id)?;
            if j.project != self.project
                || j.base != self.base
                || j.held != 0
                || record.index >= self.plan.phases.len()
            {
                return Err("Invalid roadmap history".into());
            }
            index = record.index;
            if passed(&j) {
                index += 1;
                if index == self.plan.phases.len() {
                    return Ok(None);
                }
                prior = j.id;
                inherited = editor::digest(&j.diff);
            } else {
                if j.stage != "interrupted"
                    && (auto || !matches!(j.stage.as_str(), "stopped" | "paused" | "error"))
                {
                    return Err("Нужна ручная проверка / Manual review required".into());
                }
                let old: Link =
                    serde_json::from_value(j.metadata["spec"]["road"].clone()).map_err(err)?;
                prior = old.prior;
                inherited = old.inherited;
                origin = j.id;
            }
        }
        let link = Link {
            id: self.id.clone(),
            index,
            count: self.plan.phases.len(),
            prior,
            base: self.base.clone(),
            policy: self.policy.clone(),
            deadline: self.deadline,
            inherited,
        };
        allowed(e, &link)?;
        let phase = &self.plan.phases[index];
        let goal = format!(
            "{}\n\n{}/{} · {}",
            self.plan.goal,
            index + 1,
            link.count,
            phase.title
        );
        let id = editor::digest(format!("{}-{}", self.id, history.len()))[..36].to_string();
        Ok(Some(mission::Spec {
            id,
            origin,
            task: decisions::goal(&goal, &decisions::rules(e, &self.project)?),
            road: Some(link),
            project: self.project.clone(),
            steps: phase.steps.clone(),
            quality: "economy".into(),
            check: self.plan.check.clone(),
            minutes: self.plan.minutes,
            reserve: self.plan.reserve,
            interval: 1,
            compact: true,
            run_limit: Some(0),
            ..Default::default()
        }))
    }
    async fn execute(&self, e: &Engine, auto: bool, mut restart: Option<String>) -> Res<String> {
        loop {
            let Some(mut spec) = self.next(e, auto)? else {
                return progress(e, &self.id)?
                    .pop()
                    .map(|r| r.id)
                    .ok_or("Missing mission".into());
            };
            if let Some(expected) = restart.take() {
                if auto || expected.is_empty() || spec.origin != expected {
                    return Err("Проверьте выбранную миссию / Invalid restart target".into());
                }
                // Start with the previous verified mission, keeping all attempts in history.
                spec.origin.clear();
            }
            let id = mission::begin(e, spec, Default::default()).await?;
            let j = e.get(&id)?;
            if !passed(&j) || !intermediate(&j) {
                return Ok(id);
            }
        }
    }
}
async fn run(e: &Engine, id: &str, auto: bool, arm: bool, restart: Option<String>) -> Res<String> {
    let _guard = e.road_lock.try_lock().map_err(|_| "Busy")?;
    let mut road = load(e, id)?;
    let result = async {
        road.prepare(e, auto, arm)?;
        road.execute(e, auto, restart).await
    }
    .await;
    halt(e, id)?;
    result
}
#[tauri::command]
pub async fn road_run(
    state: State<'_, Engine>,
    id: String,
    auto: bool,
    arm: bool,
    restart: Option<String>,
) -> Res<String> {
    run(&state, &id, auto, arm, restart).await
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup(tmp: &tempfile::TempDir) -> (Engine, Road) {
        let dir = tmp.path().join("project");
        fs::create_dir(&dir).unwrap();
        ws::init(&dir, true).unwrap();
        let e = Engine::open(tmp.path().join("db")).unwrap();
        let path = e.register(&dir).unwrap();
        let plan = Plan {
            goal: "Preserve prior edits".into(),
            phases: vec![
                Phase {
                    title: "First".into(),
                    steps: "Overlap fixture A price.js".into(),
                },
                Phase {
                    title: "Second".into(),
                    steps: "Overlap fixture B notes.md".into(),
                },
            ],
            check: "git".into(),
            minutes: 5,
            reserve: 20,
        };
        let r = keep(&e, path, plan, String::new()).unwrap();
        (e, r)
    }
    #[tokio::test]
    async fn restart_after_passing_gate_hands_off_verified_patch_once() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut road) = setup(&tmp);
        road.prepare(&e, false, true).unwrap();
        let spec = road.next(&e, false).unwrap().unwrap();
        let first = mission::begin(&e, spec, Default::default()).await.unwrap();
        let j = e.get(&first).unwrap();
        assert!(passed(&j) && intermediate(&j), "{}", j.error);
        drop(e);
        let e = Engine::open(tmp.path().join("db")).unwrap();
        assert_eq!(e.startup.lock().unwrap().take(), Some(road.id.clone()));
        let id = run(&e, &road.id, true, false, None).await.unwrap();
        let last = e.get(&id).unwrap();
        assert!(passed(&last) && !intermediate(&last), "{}", last.error);
        assert!(last.task.contains(&road.plan.goal));
        assert!(
            last.diff.contains("+first\n+second on verified first"),
            "{}",
            last.diff
        );
        assert_eq!(last.metadata["spec"]["road"]["prior"], first);
        assert_eq!(progress(&e, &road.id).unwrap().len(), 2);
        assert_eq!(last.cost, 0);
        assert_eq!(ws::clean(Path::new(&road.project)).unwrap(), road.base);
        assert!(run(&e, &road.id, true, false, None).await.is_err());
        assert_eq!(load(&e, &road.id).unwrap().deadline, road.deadline);
        drop(e);
        assert!(Engine::open(tmp.path().join("db"))
            .unwrap()
            .startup
            .into_inner()
            .unwrap()
            .is_none());
    }
    #[tokio::test]
    async fn interrupted_mission_reuses_verified_cursor() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut road) = setup(&tmp);
        road.prepare(&e, false, true).unwrap();
        let spec = road.next(&e, false).unwrap().unwrap();
        let first = mission::begin(&e, spec, Default::default()).await.unwrap();
        let mut j = e.get(&first).unwrap();
        j.stage = "working".into();
        j.metadata["approved"] = json!(false);
        e.save(&j, false).unwrap();
        drop(e);
        let e = Engine::open(tmp.path().join("db")).unwrap();
        let id = run(&e, &road.id, true, false, None).await.unwrap();
        let history = progress(&e, &road.id).unwrap();
        assert_eq!(history.len(), 3);
        assert_eq!(history[0].stage, "interrupted");
        let resumed = e.get(&history[1].id).unwrap();
        assert_eq!(resumed.source, first);
        assert_eq!(resumed.metadata["agents"], j.metadata["agents"]);
        assert!(passed(&e.get(&id).unwrap()));
    }
    #[tokio::test]
    async fn unchanged_patch_cannot_unlock_following_mission() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut road) = setup(&tmp);
        road.plan.phases.insert(1, road.plan.phases[0].clone());
        let road = keep(&e, road.project, road.plan, road.id).unwrap();
        let id = run(&e, &road.id, false, true, None).await.unwrap();
        let j = e.get(&id).unwrap();
        assert_eq!(j.stage, "paused", "{}", j.error);
        assert!(j.error.contains("No progress"), "{}", j.error);
        assert_eq!(progress(&e, &road.id).unwrap().len(), 2);
        assert!(run(&e, &road.id, true, false, None).await.is_err());
    }
    #[tokio::test]
    async fn deadline_changes_stop_and_opt_out_prevent_spending() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut r) = setup(&tmp);
        r.prepare(&e, false, false).unwrap();
        assert!(run(&e, &r.id, true, false, None).await.is_err());
        r.prepare(&e, false, true).unwrap();
        halt(&e, &r.id).unwrap();
        assert!(run(&e, &r.id, true, false, None).await.is_err());
        r.prepare(&e, false, true).unwrap();
        e.db.lock()
            .unwrap()
            .execute("UPDATE roads SET data=json_set(data,'$.deadline',1)", [])
            .unwrap();
        assert!(run(&e, &r.id, true, false, None)
            .await
            .unwrap_err()
            .contains("expired"));
        r.prepare(&e, false, true).unwrap();
        e.db.lock()
            .unwrap()
            .execute("UPDATE projects SET memory='new policy'", [])
            .unwrap();
        assert!(run(&e, &r.id, true, false, None)
            .await
            .unwrap_err()
            .contains("changed"));
        assert!(progress(&e, &r.id).unwrap().is_empty());
    }
    #[tokio::test]
    async fn manual_retry_keeps_first_mission_and_rejects_stale_request() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut road) = setup(&tmp);
        road.prepare(&e, false, false).unwrap();
        let first = mission::begin(
            &e,
            road.next(&e, false).unwrap().unwrap(),
            Default::default(),
        )
        .await
        .unwrap();
        let second = mission::begin(
            &e,
            road.next(&e, false).unwrap().unwrap(),
            Default::default(),
        )
        .await
        .unwrap();
        let mut job = e.get(&second).unwrap();
        job.stage = "paused".into();
        job.metadata["approved"] = json!(false);
        job.diff.push_str("unverified");
        e.save(&job, false).unwrap();
        assert!(run(&e, &road.id, false, false, Some(first.clone()))
            .await
            .is_err());
        let id = run(&e, &road.id, false, false, Some(second)).await.unwrap();
        let j = e.get(&id).unwrap();
        assert!(passed(&j), "{}", j.error);
        assert!(j.diff.contains("second on verified first"));
        assert!(!j.diff.contains("unverified"));
        assert_eq!(j.metadata["spec"]["road"]["prior"], first);
        assert!(j.source.is_empty());
        assert_eq!(progress(&e, &road.id).unwrap().len(), 3);
    }
    #[tokio::test]
    async fn empty_suite_stops_roadmap_before_next_worker() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut r) = setup(&tmp);
        r.plan.check = "python".into();
        let r = keep(&e, r.project, r.plan, r.id).unwrap();
        let id = run(&e, &r.id, false, true, None).await.unwrap();
        let j = e.get(&id).unwrap();
        assert_eq!(j.stage, "paused", "{}", j.error);
        assert_eq!(j.metadata["verified"], 0);
        assert_eq!(j.metadata["gates"][0]["passed"], false);
        assert_eq!(progress(&e, &r.id).unwrap().len(), 1);
        assert!(run(&e, &r.id, true, false, None).await.is_err());
    }
    #[test]
    fn bounded_and_versioned_roadmap() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, r) = setup(&tmp);
        assert!(keep(&e, r.project, r.plan.clone(), String::new()).is_err());
        let mut p = r.plan;
        p.phases[0].steps = "work\n".repeat(60);
        assert!(p.validate().is_err());
        p.phases[0].steps = "+".into();
        assert!(p.validate().is_err());
    }
}
