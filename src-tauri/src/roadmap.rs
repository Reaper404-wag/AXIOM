//! A project has one current roadmap. Mission jobs are the durable cursor:
//! a crash after a passing gate must never enqueue the same work again.
use super::*;
#[path = "architect.rs"]
pub mod architect;
#[path = "automatic.rs"]
pub mod automatic;
#[path = "cycle.rs"]
pub mod cycle;
#[path = "outlook.rs"]
pub mod outlook;
use mission::{
    director::{History, Round, Team},
    Keys,
};
use rusqlite::OptionalExtension;

#[derive(Clone, Serialize, Deserialize)]
pub struct Phase {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    meta: Option<cycle::Meta>,
    #[serde(default)]
    after: Vec<usize>,
    #[serde(default)]
    files: String,
    title: String,
    steps: String,
}
impl Phase {
    fn scope(&self) -> Vec<String> {
        self.files
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect()
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Plan {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    lead: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    control: String,
    #[serde(default)]
    design: Option<architect::Design>,
    #[serde(default)]
    team: Option<Team>,
    goal: String,
    phases: Vec<Phase>,
    check: String,
    minutes: u64,
    reserve: u8,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Road {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    fix_tests: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    batch: Option<cycle::Batch>,
    id: String,
    project: String,
    plan: Plan,
    base: String,
    policy: String,
    deadline: u64,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Link {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fix_tests: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cycle: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lead: bool,
    #[serde(skip)]
    pub adjustments: std::collections::BTreeMap<String, i32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub control: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comparison: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<Team>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    #[serde(default)]
    pub future: usize,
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
        if self.lead && self.check == "git" && self.control.is_empty() {
            return Err("Для техлида нужен набор тестов / Tech lead requires a test suite".into());
        }
        if !self.control.is_empty()
            && (self.control == self.check
                || !matches!(self.control.as_str(), "node" | "cargo" | "npm" | "python"))
        {
            return Err(
                "Для финала выберите другой набор тестов / Choose another final suite".into(),
            );
        }
        if !(1..=12).contains(&self.phases.len())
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
        if let Some(team) = &self.team {
            team.validate()?;
        }
        if let Some(d) = &self.design {
            d.acceptance().validate()?;
            if d.summary.len() > 4000 || d.summary.trim().is_empty() {
                return Err("Invalid design summary".into());
            }
        }
        let mut count = 0;
        for (i, phase) in self.phases.iter().enumerate() {
            let mut seen = std::collections::BTreeSet::new();
            if phase
                .after
                .iter()
                .any(|id| *id == 0 || *id > i || !seen.insert(*id))
            {
                return Err(
                    "Миссия должна идти после своих зависимостей / Invalid prerequisite order"
                        .into(),
                );
            }
            if phase.title.trim().is_empty() || phase.title.len() > 300 || phase.steps.len() > 48000
            {
                return Err("Проверьте название и шаги / Invalid mission".into());
            }
            if phase.files.len() > 2048 {
                return Err("File list too long".into());
            }
            if let Some(team) = &self.team {
                let files = phase.scope();
                if files.len() > 8
                    || (files.is_empty() && !team.models.iter().any(|m| m == "Codex"))
                {
                    return Err("Для каждой миссии выберите до 8 файлов или разрешите Codex / Missing file scope".into());
                }
                for name in &files {
                    author::validate(name)?;
                }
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
    db.execute_batch("CREATE TABLE IF NOT EXISTS designs(project TEXT PRIMARY KEY, binding TEXT NOT NULL,data TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS cycles(project TEXT PRIMARY KEY,data TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS roads(id TEXT PRIMARY KEY,project TEXT UNIQUE NOT NULL,data TEXT NOT NULL, armed INTEGER NOT NULL DEFAULT 0, halted INTEGER NOT NULL DEFAULT 0);
    CREATE INDEX IF NOT EXISTS project_roads ON jobs(json_extract(data,'$.project'),json_extract(data,'$.metadata.spec.road.id')) WHERE json_extract(data,'$.mode')='mission' AND json_extract(data,'$.metadata.spec.road.id') IS NOT NULL;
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
fn check_files(e: &Engine, project: &str, plan: &Plan) -> Res<()> {
    if let Some(d) = &plan.design {
        d.check(&ws::clean(Path::new(project))?, &policy(e, project)?)?;
    }
    if plan.team.is_some() || plan.design.is_some() || plan.phases.iter().any(|p| p.meta.is_some())
    {
        let rules = decisions::rules(e, project)?;
        for phase in &plan.phases {
            let files = phase.scope();
            if files.is_empty() {
                continue;
            }
            let mut unique = std::collections::BTreeSet::new();
            for name in &files {
                author::validate(name)?;
                decisions::allow(&rules, name)?;
                if files.len() > 8 || !unique.insert(name.to_lowercase()) {
                    return Err("Проверьте список файлов / Invalid file list".into());
                }
            }
            // For Codex these paths are planning hints, including files in
            // directories yet to be created. Scoped models must be able to
            // load the exact authorized context before the plan is saved.
            if plan
                .team
                .as_ref()
                .is_some_and(|t| t.models.iter().any(|m| m != "Codex"))
            {
                let dir = Path::new(project);
                author::check_tracking(dir, &author::load(dir, &files)?)?;
            }
        }
    }
    Ok(())
}
fn keep(e: &Engine, project: String, plan: Plan, previous: String) -> Res<Road> {
    let _guard = e.road_lock.try_lock().map_err(|_| "Busy")?;
    store_road(e, project, plan, previous, None, None)
}
fn store_road(
    e: &Engine,
    project: String,
    plan: Plan,
    previous: String,
    batch: Option<cycle::Batch>,
    pin: Option<(String, String)>,
) -> Res<Road> {
    e.memory(&project)?;
    if !previous.is_empty() && load(e, &previous)?.batch.is_some_and(|b| !b.retired) {
        return Err("Сначала завершите этап в разделе «Цикл проекта» / Close the active project batch first".into());
    }
    plan.validate()?;
    check_files(e, &project, &plan)?;
    let id = editor::digest(format!(
        "{project}:{}:{previous}:{}",
        now(),
        json!([plan, batch])
    ));
    let fix_tests = pin.is_some() && automatic::fix_tests(&plan);
    let (base, policy) = pin.unwrap_or_default();
    let road = Road {
        fix_tests,
        batch,
        id,
        project,
        plan,
        base,
        policy,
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
    pending: String,
    lead: String,
}
fn progress(e: &Engine, id: &str) -> Res<Vec<Record>> {
    let db = e.db.lock().unwrap();
    let mut stmt=db.prepare("SELECT id,json_extract(data,'$.metadata.spec.road.index'),json_extract(data,'$.stage'),json_extract(data,'$.error'),json_extract(data,'$.metadata.verified'),coalesce(json_extract(data,'$.metadata.accept.pending'),''),coalesce(json_extract(data,'$.metadata.lead.status'),'') FROM jobs WHERE json_extract(data,'$.mode')='mission' AND json_extract(data,'$.metadata.spec.road.id')=? ORDER BY rowid").map_err(err)?;
    let rows = stmt
        .query_map([id], |r| {
            Ok(Record {
                id: r.get(0)?,
                index: r.get(1)?,
                stage: r.get(2)?,
                error: r.get(3)?,
                verified: r.get(4)?,
                pending: r.get(5)?,
                lead: r.get(6)?,
            })
        })
        .map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}
// All attempts share one cap. Only parents own reservations and charges.
pub(super) fn totals(e: &Engine, id: &str) -> Res<continuation::Totals> {
    e.db.lock().unwrap().query_row(
       "SELECT coalesce(sum(json_extract(data,'$.cost')),0),coalesce(sum(json_extract(data,'$.held')),0),count(*),coalesce(sum(json_extract(data,'$.metadata.accept.local_count')),0)
        FROM jobs WHERE json_extract(data,'$.mode')='mission' AND json_extract(data,'$.metadata.spec.road.id')=?",
       [id],|r|Ok(continuation::Totals{spent:r.get(0)?,held:r.get(1)?,launches:r.get(2)?,followups:r.get(3)?,..Default::default()})).map_err(err)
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
    Ok(json!({"road":load(&state,&id)?,"jobs":progress(&state,&id)?,"totals":totals(&state,&id)?}))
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
        if let Some(b) = &self.batch {
            b.validate(&base, &policy)?;
        }
        if let Some(d) = &self.plan.design {
            d.check(&base, &policy)?;
        }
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
        let phase = &self.plan.phases[index];
        let team = self.plan.team.clone();
        // A comparison changes only the assigned providers. Keep limits, strategy,
        // test configuration, project rules and input revision in the cohort.
        let mut comparable = self.plan.clone();
        if let Some(team) = &mut comparable.team {
            team.models.clear();
        }
        if let Some(design) = &mut comparable.design {
            design.tokens = 0;
        }
        let link = Link {
            fix_tests: self.fix_tests,
            cycle: self.batch.is_some(),
            lead: self.plan.lead,
            adjustments: match &team {
                Some(t) => quality::adjustments(e, &self.project, &self.id, t)?,
                None => Default::default(),
            },
            comparison: if memory::enabled(&e.db.lock().unwrap(), &self.project)? {
                editor::digest(json!([self.base, self.policy, comparable]).to_string())
            } else {
                String::new()
            },
            control: self.plan.control.clone(),
            future: self
                .plan
                .phases
                .iter()
                .skip(index + 1)
                .map(|p| p.steps.lines().filter(|s| !s.trim().is_empty()).count())
                .sum(),
            files: if team.is_some() {
                phase.scope()
            } else {
                vec![]
            },
            team: team.clone(),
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
        let goal = self.goal(index);
        let id = editor::digest(format!("{}-{}", self.id, history.len()))[..36].to_string();
        Ok(Some(mission::Spec {
            id,
            origin,
            task: decisions::goal(&goal, &decisions::rules(e, &self.project)?),
            acceptance: self.final_policy(index),
            road: Some(link),
            project: self.project.clone(),
            steps: phase.steps.clone(),
            quality: team
                .as_ref()
                .map(|t| t.quality.clone())
                .unwrap_or("economy".into()),
            cache: team.is_some(),
            baseline: (team.is_some()
                || self.plan.lead
                || self.batch.as_ref().is_some_and(|b| b.regression))
                && self.plan.check != "git",
            retry: team.as_ref().is_some_and(|t| t.repair) as u8,
            check: self.plan.check.clone(),
            minutes: self.plan.minutes,
            reserve: self.plan.reserve,
            interval: 1,
            compact: true,
            run_limit: Some(team.as_ref().map_or(0, |t| t.cap)),
            ..Default::default()
        }))
    }
    fn final_policy(&self, index: usize) -> Option<mission::acceptance::Policy> {
        self.plan
            .design
            .as_ref()
            .filter(|_| index + 1 == self.plan.phases.len())
            .map(|d| d.acceptance())
    }
    fn goal(&self, index: usize) -> String {
        let mut goal = format!(
            "{}\n\n{}/{} · {}",
            self.plan.goal,
            index + 1,
            self.plan.phases.len(),
            self.plan.phases[index].title
        );
        if self.batch.is_some() {
            if let Some(meta) = &self.plan.phases[index].meta {
                goal.push_str(&format!(
                    "\nExpected result for this milestone: {}",
                    meta.criterion
                ));
            }
        }
        if let Some(d) = &self.plan.design {
            if index + 1 < self.plan.phases.len() {
                goal = d.acceptance().describe(&goal);
            }
            goal.push_str("\nDesign context (not additional tasks): ");
            goal.push_str(&d.summary);
        }
        goal
    }
    async fn execute(
        &self,
        e: &Engine,
        auto: bool,
        mut restart: Option<String>,
        mut confirm: Option<String>,
        keys: &Keys,
        budget: u64,
    ) -> Res<String> {
        loop {
            let Some(mut spec) = self.next(e, auto)? else {
                return progress(e, &self.id)?
                    .pop()
                    .map(|r| r.id)
                    .ok_or("Missing mission".into());
            };
            if let Some(key) = confirm.take() {
                if auto
                    || restart.is_some()
                    || spec.origin.is_empty()
                    || key.len() != 64
                    || spec.acceptance.is_none()
                {
                    return Err("Invalid acceptance confirmation".into());
                }
                spec.accept_confirm = key;
            }
            if let Some(expected) = restart.take() {
                if auto || expected.is_empty() || spec.origin != expected {
                    return Err("Проверьте выбранную миссию / Invalid restart target".into());
                }
                // Start with the previous verified mission, keeping all attempts in history.
                spec.origin.clear();
            }
            spec.budget = budget;
            let id = mission::begin(e, spec, keys.clone()).await?;
            let j = e.get(&id)?;
            if !passed(&j) || !intermediate(&j) {
                return Ok(id);
            }
        }
    }
}
#[cfg(test)]
async fn run(e: &Engine, id: &str, auto: bool, arm: bool, restart: Option<String>) -> Res<String> {
    launch(e, id, auto, arm, restart, &Keys::new(), 0).await
}
#[cfg(test)]
async fn launch(
    e: &Engine,
    id: &str,
    auto: bool,
    arm: bool,
    restart: Option<String>,
    keys: &Keys,
    budget: u64,
) -> Res<String> {
    launch_inner(e, id, auto, arm, restart, None, keys, budget).await
}
async fn launch_inner(
    e: &Engine,
    id: &str,
    auto: bool,
    arm: bool,
    restart: Option<String>,
    confirm: Option<String>,
    keys: &Keys,
    budget: u64,
) -> Res<String> {
    let _guard = e.road_lock.try_lock().map_err(|_| "Busy")?;
    let mut road = load(e, id)?;
    let result = async {
        if let Some(team) = &road.plan.team {
            if arm || auto {
                return Err("Команду запускают вручную / Team requires an unlocked session".into());
            }
            if budget > 1_000_000_000 {
                return Err("Invalid API cap".into());
            }
            team.check_keys(keys)?;
        }
        road.prepare(e, auto, arm)?;
        road.execute(e, auto, restart, confirm, keys, budget).await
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
    confirm: Option<String>,
    keys: Option<Keys>,
    budget: Option<u64>,
) -> Res<String> {
    let result = launch_inner(
        &state,
        &id,
        auto,
        arm,
        restart,
        confirm,
        &keys.unwrap_or_default(),
        budget.unwrap_or(0),
    )
    .await;
    state.trace(TestEvent::Roadmap, result.as_ref().err());
    result
}

fn preview(e: &Engine, road: &Road, keys: &Keys, budget: u64) -> Res<Value> {
    if !road.base.is_empty() {
        return Err("План уже запущен / Already started".into());
    }
    let team = road.plan.team.as_ref().ok_or("Select team")?;
    team.validate()?;
    team.check_keys(keys)?;
    let dir = Path::new(&road.project);
    let base = ws::clean(dir)?;
    if let Some(b) = &road.batch {
        b.validate(&base, &policy(e, &road.project)?)?;
    }
    check_files(e, &road.project, &road.plan)?;
    let initial = budget.saturating_sub(advisors::used(e)?).min(team.cap);
    let picks = rank_steps(e, road, keys, initial, 0, false)?;
    let estimate = picks.iter().map(|(_, pick)| pick.price).sum::<u64>();
    let expected = picks.iter().map(|(_, p)| p.expected_cost()).sum::<u64>();
    let picks = picks
        .into_iter()
        .map(|(index, pick)| json!({"index":index,"pick":pick}))
        .collect::<Vec<_>>();
    Ok(json!({"assignments":picks,"estimate":estimate,"expected":expected,"available":initial}))
}

// The launch preview never relaxes the cap. A projection can price the
// unworkable suffix but cannot dispatch it or produce a launch token.
fn rank_steps(
    e: &Engine,
    road: &Road,
    keys: &Keys,
    mut available: u64,
    mut skip: usize,
    projection: bool,
) -> Res<Vec<(usize, mission::director::Pick)>> {
    let team = road.plan.team.as_ref().ok_or("Select team")?;
    let dir = Path::new(&road.project);
    let mut history = History::load(e, &road.project)?;
    history.adjustments = quality::adjustments(e, &road.project, &road.id, team)?;
    let rules = decisions::rules(e, &road.project)?;
    let mut picks = vec![];
    let mut touched = std::collections::BTreeSet::new();
    // Future batches run against later commits. Do not promise cache hits there.
    let mut full = projection && road.id.is_empty() && road.batch.is_some();
    let mut previous: Option<String> = None;
    let mut remaining = road
        .plan
        .phases
        .iter()
        .map(|p| p.steps.lines().filter(|s| !s.trim().is_empty()).count())
        .sum::<usize>();
    for (index, phase) in road.plan.phases.iter().enumerate() {
        let files = phase.scope();
        let mut goal = decisions::goal(&road.goal(index), &rules);
        if let Some(p) = road.final_policy(index) {
            goal = p.describe(&goal)
        }
        for (wave, group) in mission::waves(&phase.steps, false)?.iter().enumerate() {
            if skip > 0 {
                skip -= 1;
                remaining = remaining.saturating_sub(1);
                full = true;
                continue;
            }
            let allow_cache = !full && !files.iter().any(|name| touched.contains(name));
            let mut round = Round {
                check: &road.plan.check,
                previous: previous.as_deref().map(|name| (name, false)),
                project: &road.project,
                dir,
                goal: &goal,
                team,
                files: &files,
                available,
                keys,
                history: &history,
                repair_from: None,
                allow_cache,
                remaining,
            };
            let pick = match round.rank(e, wave, &group[0]) {
                Ok(p) => p,
                Err(_) if projection => {
                    round.available = u64::MAX;
                    round.rank(e, wave, &group[0])?
                }
                Err(msg) => return Err(msg),
            };
            previous = Some(pick.model.clone());
            full |= pick.model == "Codex";
            touched.extend(files.iter().cloned());
            available = available.saturating_sub(pick.price);
            remaining = remaining.saturating_sub(1);
            picks.push((index, pick));
        }
    }
    Ok(picks)
}
#[tauri::command]
pub async fn road_preview(
    state: State<'_, Engine>,
    id: String,
    keys: Keys,
    budget: u64,
) -> Res<Value> {
    preview(&state, &load(&state, &id)?, &keys, budget)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn forecast_skips_verified_steps_and_never_charges() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut r) = setup(&tmp);
        r.base = "test".into();
        e.db.lock()
            .unwrap()
            .execute(
                "UPDATE roads SET data=? WHERE id=?",
                params![json!(r).to_string(), r.id],
            )
            .unwrap();
        let old = Job {
            id: "prior".into(),
            project: r.project.clone(),
            mode: "mission".into(),
            stage: "paused".into(),
            metadata: json!({"spec":{"road":{"id":r.id,"index":0}},"verified":1}),
            ..Default::default()
        };
        e.save(&old, true).unwrap();
        let quote = outlook::calculate(
            &e,
            &r.project,
            outlook::Target::Road { id: r.id.clone() },
            &Keys::new(),
            0,
        )
        .await
        .unwrap();
        assert_eq!(quote["verified"], 1);
        assert_eq!(quote["total"], 1);
        assert_eq!(quote["blocked"]["phase"], 2);
        assert_eq!(advisors::used(&e).unwrap(), 0);
        assert!(outlook::calculate(
            &e,
            "other",
            outlook::Target::Road { id: r.id },
            &Keys::new(),
            0
        )
        .await
        .is_err());
    }
    fn setup(tmp: &tempfile::TempDir) -> (Engine, Road) {
        let dir = tmp.path().join("project");
        fs::create_dir(&dir).unwrap();
        ws::init(&dir, true).unwrap();
        let e = Engine::open(tmp.path().join("db")).unwrap();
        let path = e.register(&dir).unwrap();
        let plan = Plan {
            lead: false,
            control: String::new(),
            design: None,
            team: None,
            goal: "Preserve prior edits".into(),
            phases: vec![
                Phase {
                    meta: None,
                    after: vec![],
                    files: String::new(),
                    title: "First".into(),
                    steps: "Overlap fixture A price.js".into(),
                },
                Phase {
                    meta: None,
                    after: vec![],
                    files: String::new(),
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

    fn coordinated(e: &Engine, mut r: Road) -> Road {
        r.plan.team = Some(Team {
            models: vec!["Claude".into(), "Gemini".into()],
            quality: "balanced".into(),
            cap: 250000,
            repair: true,
        });
        r.plan.phases[0].steps = "Fix price.js".into();
        r.plan.phases[0].files = "price.js".into();
        r.plan.phases[1].steps = "Document in README style in example.md".into();
        r.plan.phases[1].files = "example.md".into();
        keep(e, r.project, r.plan, r.id).unwrap()
    }
    #[tokio::test]
    async fn budget_shortfall_is_priced_without_authorizing_work() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, r) = setup(&tmp);
        let r = coordinated(&e, r);
        let q = outlook::calculate(
            &e,
            &r.project,
            outlook::Target::Auto {
                plan: Box::new(r.plan.clone()),
            },
            &offline(),
            0,
        )
        .await
        .unwrap();
        assert_eq!(q["available"], 0);
        assert!(q["api"].as_u64().unwrap() > 0);
        assert_eq!(q["covered"], 0);
        assert_eq!(q["codex"], 0);
        assert_eq!(q["rows"].as_array().unwrap().len(), 2);
        assert_eq!(q["rounds"], 0);
        assert!(!q.to_string().contains("fixture-key"));
        assert!(preview(&e, &r, &offline(), 0).is_err());
        assert_eq!(advisors::used(&e).unwrap(), 0);
        let live = preview(&e, &r, &offline(), 250000).unwrap();
        let priced = outlook::calculate(
            &e,
            &r.project,
            outlook::Target::Road { id: r.id.clone() },
            &offline(),
            250000,
        )
        .await
        .unwrap();
        assert_eq!(live["estimate"], priced["api"]);
        assert_eq!(priced["covered"], 2);
        assert!(progress(&e, &r.id).unwrap().is_empty());
    }
    fn offline() -> Keys {
        Keys::from([
            ("Claude".into(), "fixture-key".into()),
            ("Gemini".into(), "fixture-key".into()),
        ])
    }

    pub(super) fn add_control(root: &Path) {
        fs::write(root.join("price.test.mjs"),r#"import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
const src = readFileSync('price.js', 'utf8');
const {price} = await import('data:text/javascript,'+encodeURIComponent(src));
test('discount',()=>assert.deepEqual([price(200,15), price(100,0),price(300,100),price(40,12.5)],[170,100,0,35]));
"#).unwrap();
        ws::git(root, &["add", "price.test.mjs"]).unwrap();
        ws::git(
            root,
            &[
                "-c",
                "user.name=AXIOM",
                "-c",
                "user.email=local@axiom.invalid",
                "commit",
                "--no-gpg-sign",
                "-m",
                "control",
            ],
        )
        .unwrap();
    }
    fn with_lead(tmp: &tempfile::TempDir, step: &str) -> (Engine, Road) {
        let (e, mut r) = setup(tmp);
        mission::tests::price_suite(Path::new(&r.project), false);
        r.plan.lead = true;
        r.plan.check = "python".into();
        r.plan.phases.truncate(1);
        r.plan.phases[0].steps = step.into();
        let road = keep(&e, r.project, r.plan, r.id).unwrap();
        (e, road)
    }
    #[tokio::test]
    async fn lead_two_file_plan_rechecks_and_continues_the_roadmap() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut r) = with_lead(&tmp, "Lead fixture pair");
        let root = Path::new(&r.project);
        fs::write(root.join("package.json"), r#"{"type":"module"}"#).unwrap();
        fs::write(root.join("contract.test.mjs"),r#"import test from 'node:test';
import assert from 'node:assert/strict';
import {price} from './price.js';
test('cross module units',()=>assert.deepEqual([price(200,15),price(300,100),price(40,12.5)],[170,0,35]));
"#).unwrap();
        ws::git(root, &["add", "package.json", "contract.test.mjs"]).unwrap();
        ws::git(
            root,
            &[
                "-c",
                "user.name=AXIOM",
                "-c",
                "user.email=local@axiom.invalid",
                "commit",
                "--no-gpg-sign",
                "-m",
                "suite",
            ],
        )
        .unwrap();
        let base = ws::clean(root).unwrap();
        r.plan.control = "node".into();
        r.plan.phases.push(Phase {
            meta: None,
            title: "Next".into(),
            steps: "Overlap fixture A price.js".into(),
            files: String::new(),
            after: vec![1],
        });
        let r = keep(&e, r.project, r.plan, r.id).unwrap();
        let id = run(&e, &r.id, false, false, None).await.unwrap();
        let j = e.get(&id).unwrap();
        assert!(passed(&j), "{} {}", j.error, j.metadata["lead"]);
        let jobs = progress(&e, &r.id).unwrap();
        assert_eq!(jobs.len(), 2);
        let before = e.get(&jobs[0].id).unwrap();
        let lead = &before.metadata["lead"];
        assert_eq!(lead["status"], "resolved");
        assert_eq!(lead["completed"], 2);
        assert_eq!(lead["edits"][0]["path"], "rate.js");
        assert_eq!(lead["edits"][1]["path"], "price.js");
        assert_eq!(before.metadata["attempts"], 0);
        assert_eq!(before.metadata["gates"][0]["passed"], false);
        assert_eq!(before.metadata["gates"][1]["passed"], true);
        assert_eq!(j.metadata["control_result"], "passed");
        assert!(
            j.diff.contains(" / rate;")
                && j.diff.contains("rate = 100;")
                && j.diff.contains("shared.txt")
        );
        let q = quality::report(&e, &r.project).unwrap();
        assert_eq!(q["all"]["first"], 0);
        assert_eq!(q["all"]["interventions"], 1);
        assert_eq!(q["all"]["recovered"], 1);
        assert_eq!(ws::clean(Path::new(&r.project)).unwrap(), base);
    }
    #[tokio::test]
    async fn lead_rechecks_acceptance_after_manual_override_and_failed_control() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut r) = with_lead(&tmp, "Architect fixture price.js");
        add_control(Path::new(&r.project));
        r.plan.control = "node".into();
        r.plan.design = Some(architect::Design {
            summary: "Discount".into(),
            criteria: vec!["Apply the percentage".into()],
            correct: false,
            base: ws::clean(Path::new(&r.project)).unwrap(),
            policy: policy(&e, &r.project).unwrap(),
            tokens: 0,
        });
        r = keep(&e, r.project, r.plan, r.id).unwrap();
        let first = run(&e, &r.id, false, false, None).await.unwrap();
        let j = e.get(&first).unwrap();
        assert!(j.metadata["lead"]["status"] == "");
        let key = j.metadata["accept"]["pending"]
            .as_str()
            .unwrap()
            .to_string();
        let id = launch_inner(&e, &r.id, false, false, None, Some(key), &Keys::new(), 0)
            .await
            .unwrap();
        let j = e.get(&id).unwrap();
        assert!(passed(&j), "{} {}", j.error, j.metadata["lead"]);
        assert_eq!(j.metadata["lead"]["status"], "resolved");
        assert_eq!(j.metadata["accept"]["manual"], "");
        assert_eq!(j.metadata["accept"]["reports"].as_array().unwrap().len(), 2);
        assert_eq!(j.metadata["accept"]["strategy"], "passed");
        assert_eq!(j.metadata["control_result"], "passed");
        let q = quality::report(&e, &r.project).unwrap();
        assert_eq!(q["all"]["caught"], 1);
        assert_eq!(q["all"]["recovered"], 1);
    }
    #[tokio::test]
    async fn lead_architecture_conflict_preserves_rule_and_consumes_one_review_across_restarts() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, r) = with_lead(&tmp, "Lead fixture conflict");
        e.db.lock().unwrap().execute("INSERT INTO architecture_log(project,previous,rule,protect,why,retired,created) VALUES(?,0,'Use fractions','contracts','',0,1)",[&r.project]).unwrap();
        let initial = decisions::rules(&e, &r.project).unwrap();
        let first = run(&e, &r.id, false, false, None).await.unwrap();
        let j = e.get(&first).unwrap();
        assert_eq!(j.stage, "paused", "{}", j.error);
        assert_eq!(j.metadata["lead"]["status"], "decision");
        assert_eq!(j.metadata["lead"]["decision"], 1);
        assert_eq!(j.metadata["lead"]["completed"], 0);
        drop(e);
        let e = Engine::open(tmp.path().join("db")).unwrap();
        assert!(run(&e, &r.id, false, false, None).await.is_err());
        let next = run(&e, &r.id, false, false, Some(first)).await.unwrap();
        let j = e.get(&next).unwrap();
        assert_eq!(j.stage, "paused");
        assert_eq!(j.metadata["lead"]["status"], "");
        assert_eq!(j.metadata["agents"].as_array().unwrap().len(), 1);
        assert_eq!(decisions::rules(&e, &r.project).unwrap(), initial);
    }
    #[tokio::test]
    async fn lead_rejects_test_edits_and_never_issues_partial_patch() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, r) = with_lead(&tmp, "Lead fixture escape");
        let id = run(&e, &r.id, false, false, None).await.unwrap();
        let j = e.get(&id).unwrap();
        assert_eq!(j.stage, "paused");
        assert!(j.error.contains("scope mismatch"), "{}", j.error);
        assert_eq!(j.metadata["lead"]["status"], "blocked");
        assert!(!j.diff.contains("out of bounds"));
        assert!(!passed(&j));
    }
    #[tokio::test]
    async fn lead_preflight_blocks_paid_revision_at_zero_remaining_budget() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut r) = with_lead(&tmp, "Fix price.js");
        r.plan.team = Some(Team {
            models: vec!["Claude".into()],
            quality: "auto".into(),
            cap: 0,
            repair: false,
        });
        r.plan.phases[0].files = "price.js".into();
        r = keep(&e, r.project, r.plan, r.id).unwrap();
        r.prepare(&e, false, false).unwrap();
        let spec = r.next(&e, false).unwrap().unwrap();
        mission::tests::cache_director_repair(&e, &spec);
        let id = mission::begin(&e, spec, offline()).await.unwrap();
        let j = e.get(&id).unwrap();
        assert_eq!(
            j.metadata["lead"]["status"], "budget",
            "{} {}",
            j.error, j.metadata["lead"]
        );
        assert_eq!(j.metadata["agents"].as_array().unwrap().len(), 2);
        assert_eq!((j.cost, j.held), (0, 0));
    }
    #[tokio::test]
    async fn calibrated_preview_matches_live_dispatch_and_actual_receipt() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut r) = setup(&tmp);
        mission::tests::price_suite(Path::new(&r.project), false);
        r.plan.check = "python".into();
        r.plan.phases.truncate(1);
        r.plan.phases[0].steps = "Add case one\nAdd case two\nAdd case three".into();
        r.plan.phases[0].files = "example.md".into();
        r.plan.team = Some(Team {
            models: vec!["DeepSeek".into(), "Gemini".into()],
            quality: "auto".into(),
            cap: 250000,
            repair: false,
        });
        let mut keys = Keys::from([
            ("Gemini".into(), "fixture-key".into()),
            ("DeepSeek".into(), "fixture-key".into()),
        ]);
        let quote = preview(&e, &r, &keys, 250000).unwrap();
        for (i, item) in quote["assignments"].as_array().unwrap().iter().enumerate() {
            let mut picks = vec![];
            for (provider, price) in [("Gemini", 500), ("DeepSeek", 2000)] {
                let mut p = item["pick"].clone();
                p["model"] = json!(provider);
                p["paid"] = json!(price);
                p["verdict"] = json!("passed");
                p["after"] = json!(format!("{provider}-{i}"));
                picks.push(p);
            }
            e.save(&Job{id:format!("sample-{i}"),mode:"mission".into(),project:r.project.clone(),stage:"ready".into(),diff:format!("diff-{i}"),
                metadata:json!({"spec":{"check":"python","road":{"team":r.plan.team}},"approved":true,"picks":picks}),
                ..Default::default()},true).unwrap();
        }
        r.plan.phases[0].steps = "Add example.md".into();
        let r = keep(&e, r.project, r.plan, r.id).unwrap();
        let quote = preview(&e, &r, &keys, 250000).unwrap();
        let predicted = &quote["assignments"][0]["pick"];
        assert_eq!(predicted["baseline"], "DeepSeek");
        assert_eq!(predicted["model"], "Gemini");
        let (key, server) = mission::tests::fixture(true);
        keys.insert("Gemini".into(), key);
        let id = launch(&e, &r.id, false, false, None, &keys, 250000)
            .await
            .unwrap();
        let j = e.get(&id).unwrap();
        assert!(passed(&j), "{}", j.error);
        server.join().unwrap();
        let p = &j.metadata["picks"][0];
        assert_eq!(p["model"], predicted["model"]);
        assert_eq!(p["options"], predicted["options"]);
        assert_eq!(p["paid"], j.cost);
        assert!(j.cost > 0);
    }
    #[tokio::test]
    async fn matched_solo_codex_claude_and_team_run_identical_tests() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, r) = setup(&tmp);
        let root = Path::new(&r.project);
        mission::tests::price_suite(root, false);
        add_control(root);
        let base = ws::clean(root).unwrap();
        let mut r = coordinated(&e, r);
        let mut plan = r.plan.clone();
        plan.phases[0].steps = "Quality fixture price.js".into();
        plan.phases[1].steps = "Quality fixture README example.md".into();
        plan.check = "python".into();
        plan.control = "node".into();
        plan.team.as_mut().unwrap().quality = "auto".into();
        for pool in [vec!["Codex"], vec!["Claude"], vec!["Codex", "Gemini"]] {
            e.db.lock()
                .unwrap()
                .execute("DELETE FROM reviews", [])
                .unwrap();
            if pool.len() > 1 {
                // A successful Claude documentation job now outweighs the
                // default preference for handing this small step to Gemini.
                plan.team.as_mut().unwrap().models = vec!["Claude".into(), "Gemini".into()];
                let warm = keep(&e, r.project, plan.clone(), r.id).unwrap();
                let quote = preview(&e, &warm, &offline(), 250000).unwrap();
                assert_eq!(quote["assignments"][1]["pick"]["model"], "Claude");
                r = warm;
            }
            plan.team.as_mut().unwrap().models = pool.iter().map(|m| m.to_string()).collect();
            r = keep(&e, r.project, plan.clone(), r.id).unwrap();
            let forecast = preview(&e, &r, &offline(), 250000).unwrap();
            r.prepare(&e, false, false).unwrap();
            for ix in 0..2 {
                let mut spec = r.next(&e, false).unwrap().unwrap();
                spec.budget = 250000;
                let model = pool[ix.min(pool.len() - 1)];
                assert_eq!(forecast["assignments"][ix]["pick"]["model"], model);
                let mut keys = offline();
                let mock = if model != "Codex" {
                    let (key, server) = mission::tests::fixture(model == "Gemini");
                    keys.insert(model.into(), key);
                    Some(server)
                } else {
                    None
                };
                let id = mission::begin(&e, spec, keys).await.unwrap();
                let j = e.get(&id).unwrap();
                assert!(passed(&j), "{}: {}", model, j.error);
                assert_eq!(j.metadata["picks"][0]["model"], model);
                if let Some(server) = mock {
                    server.join().unwrap();
                }
                if ix == 1 {
                    assert_eq!(
                        j.metadata["control_result"], "passed",
                        "{}",
                        j.metadata["control_log"]
                    );
                    assert!(j.diff.contains("example.md"));
                }
            }
        }
        let report = quality::report(&e, &r.project).unwrap();
        assert_eq!(report["all"]["maps"], 3, "{report}");
        assert_eq!(report["all"]["controlled"], 3);
        assert_eq!(report["all"]["first"], 3);
        assert_eq!(report["pairs"], 1);
        for key in ["Claude", "Codex"] {
            assert_eq!(report["matched"][key]["solo"]["accepted"], 1);
            assert_eq!(report["matched"][key]["team"]["accepted"], 1);
        }
        assert_eq!(report["all"]["spent"], advisors::used(&e).unwrap());
        assert_eq!(ws::clean(Path::new(&r.project)).unwrap(), base);
        let q = report.to_string();
        assert!(!q.contains("price.js") && !q.contains("fixture-key"));
        let db = e.db.lock().unwrap();
        db.execute("UPDATE evidence SET hidden=1 WHERE job=(SELECT job FROM evidence ORDER BY rowid DESC LIMIT 1)",[]).unwrap();
        drop(db);
        let hidden = quality::report(&e, &r.project).unwrap();
        assert_eq!(hidden["pairs"], 0);
        assert_eq!(hidden["all"]["maps"], 2);
    }

    #[tokio::test]
    async fn control_blocks_wrong_patch_after_passing_tests_and_manual_acceptance() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut r) = setup(&tmp);
        mission::tests::price_suite(Path::new(&r.project), false);
        add_control(Path::new(&r.project));
        r.plan.phases.truncate(1);
        r.plan.phases[0].steps = "Architect fixture price.js".into();
        r.plan.check = "python".into();
        r.plan.control = "python".into();
        assert!(r.plan.validate().is_err());
        r.plan.control = "node --eval".into();
        assert!(r.plan.validate().is_err());
        r.plan.control = "node".into();
        r.plan.design = Some(architect::Design {
            summary: "Discount".into(),
            criteria: vec!["Apply the percentage".into()],
            correct: false,
            base: ws::clean(Path::new(&r.project)).unwrap(),
            policy: policy(&e, &r.project).unwrap(),
            tokens: 0,
        });
        r = keep(&e, r.project, r.plan, r.id).unwrap();
        let first = run(&e, &r.id, false, false, None).await.unwrap();
        let key = e.get(&first).unwrap().metadata["accept"]["pending"]
            .as_str()
            .unwrap()
            .to_string();
        let id = launch_inner(&e, &r.id, false, false, None, Some(key), &Keys::new(), 0)
            .await
            .unwrap();
        let j = e.get(&id).unwrap();
        assert_eq!(j.metadata["accept"]["strategy"], "manual");
        assert_eq!(
            j.metadata["control_result"], "failed",
            "{}",
            j.metadata["control_log"]
        );
        assert_eq!(j.stage, "paused");
        assert!(!passed(&j));
        let report = quality::report(&e, &r.project).unwrap();
        assert_eq!(report["all"]["maps"], 1);
        assert_eq!(report["all"]["retries"], 1);
        assert_eq!(report["all"]["caught"], 1);
        assert_eq!(report["all"]["accepted"], 0);
        assert_eq!(report["all"]["per_result"], Value::Null);
    }

    #[tokio::test]
    async fn director_links_two_providers_accounts_and_replays_without_keys_on_disk() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, r) = setup(&tmp);
        let r = coordinated(&e, r);
        let quote = preview(&e, &r, &offline(), 250000).unwrap();
        assert_eq!(quote["assignments"][0]["pick"]["model"], "Claude");
        assert_eq!(quote["assignments"][1]["pick"]["model"], "Gemini");
        assert!(quote["estimate"].as_u64().unwrap() > 0);
        assert!(progress(&e, &r.id).unwrap().is_empty());
        let (a, t1) = mission::tests::fixture(false);
        let (b, t2) = mission::tests::fixture(true);
        let keys = Keys::from([("Claude".into(), a), ("Gemini".into(), b)]);
        let id = launch(&e, &r.id, false, false, None, &keys, 250000)
            .await
            .unwrap();
        let j = e.get(&id).unwrap();
        assert!(passed(&j), "{}", j.error);
        assert!(j.diff.contains("discountPercent / 100") && j.diff.contains("example.md"));
        t1.join().unwrap();
        t2.join().unwrap();
        let total = totals(&e, &r.id).unwrap();
        assert_eq!(total.launches, 2);
        assert_eq!(total.spent, advisors::used(&e).unwrap());
        assert_eq!(
            total.spent,
            j.cost + j.metadata["prior_cost"].as_u64().unwrap()
        );
        assert!(j.cost > 0);
        assert_eq!(j.metadata["picks"][0]["paid"], j.cost);
        assert_eq!(j.metadata["picks"][0]["verdict"], "format");
        assert_eq!(j.metadata["picks"][0]["model"], "Gemini");
        let copy = keep(&e, r.project, r.plan, r.id).unwrap();
        let replay = launch(&e, &copy.id, false, false, None, &offline(), 0)
            .await
            .unwrap();
        let result = e.get(&replay).unwrap();
        assert!(passed(&result), "{}", result.error);
        assert_eq!(result.diff, j.diff);
        assert_eq!(totals(&e, &copy.id).unwrap().spent, 0);
        assert_eq!(result.metadata["picks"][0]["cached"], true);
        assert!(!json!(result).to_string().contains("fixture-key"));
        assert!(!json!(load(&e, &copy.id).unwrap())
            .to_string()
            .contains("fixture-key"));
    }
    #[tokio::test]
    async fn team_preflight_rejects_broadening_bad_keys_and_automatic_spend() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, r) = setup(&tmp);
        let mut r = coordinated(&e, r);
        assert!(run(&e, &r.id, false, false, None).await.is_err());
        assert!(launch(&e, &r.id, false, true, None, &offline(), 250000)
            .await
            .is_err());
        assert!(launch(&e, &r.id, true, false, None, &offline(), 250000)
            .await
            .is_err());
        assert!(progress(&e, &r.id).unwrap().is_empty());
        assert!(preview(&e, &r, &offline(), 0).is_err());
        r.plan.phases[0].files.clear();
        assert!(r.plan.validate().is_err());
        r.plan.phases[0].files = ".env".into();
        assert!(r.plan.validate().is_err());
        let id = launch(&e, &r.id, false, false, None, &offline(), 0)
            .await
            .unwrap();
        let j = e.get(&id).unwrap();
        assert_eq!(j.stage, "paused");
        assert_eq!(j.metadata["agents"], json!([]));
        assert_eq!(j.held, 0);
    }
    #[tokio::test]
    async fn team_cap_includes_sunk_cost_even_when_restarting_mission() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, r) = setup(&tmp);
        let r = coordinated(&e, r);
        let first = launch(&e, &r.id, false, false, None, &offline(), 0)
            .await
            .unwrap();
        let mut j = e.get(&first).unwrap();
        j.cost = 250000;
        e.save(&j, false).unwrap();
        let id = launch(&e, &r.id, false, false, Some(first), &offline(), 1_000_000)
            .await
            .unwrap();
        let j = e.get(&id).unwrap();
        assert_eq!(j.metadata["prior_cost"], 250000);
        assert_eq!(j.metadata["agents"], json!([]));
        assert_eq!(j.stage, "paused");
        assert_eq!(totals(&e, &r.id).unwrap().spent, 250000);
    }
    #[tokio::test]
    async fn failure_hands_one_scoped_repair_to_another_model_then_checks_again() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut r) = setup(&tmp);
        mission::tests::price_suite(Path::new(&r.project), false);
        r.plan.check = "python".into();
        let mut r = coordinated(&e, r);
        r.prepare(&e, false, false).unwrap();
        let mut spec = r.next(&e, false).unwrap().unwrap();
        spec.budget = 0;
        mission::tests::cache_director_repair(&e, &spec);
        let id = mission::begin(&e, spec, offline()).await.unwrap();
        let j = e.get(&id).unwrap();
        assert!(passed(&j), "{} {}", j.error, j.metadata["decisions"]);
        assert_eq!(j.metadata["picks"][0]["model"], "Claude");
        assert_eq!(j.metadata["picks"][0]["verdict"], "failed");
        assert_eq!(j.metadata["picks"][1]["model"], "Gemini");
        assert_eq!(j.metadata["picks"][1]["repair"], true);
        assert_eq!(j.metadata["picks"][1]["verdict"], "passed");
        assert_eq!(j.metadata["attempts"], 1);
        let db = e.db.lock().unwrap();
        for (i, count) in [(0, 0), (1, 1)] {
            let key = j.metadata["picks"][i]["cache_key"].as_str().unwrap();
            let n: i64 = db
                .query_row("SELECT count(*) FROM reviews WHERE hash=?", [key], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(n, count);
        }
        assert_eq!(j.cost, 0);
        assert_eq!(j.metadata["gates"].as_array().unwrap().len(), 2);
    }
}
