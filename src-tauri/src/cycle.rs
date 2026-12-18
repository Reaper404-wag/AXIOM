//! Project backlog, release scheduling and proof of delivery. The immutable
//! roadmap and its existing job ledger own execution, reservations and retries.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    kind: String,
    priority: u8,
    pub(super) criterion: String,
}
impl Meta {
    pub(super) fn validate(&self) -> Res<()> {
        if !(1..=3).contains(&self.priority)
            || !matches!(self.kind.as_str(), "feature" | "regression" | "debt")
            || self.criterion.trim().is_empty()
            || self.criterion.len() > 480
            || self.criterion.chars().any(char::is_control)
        {
            return Err(
                "Проверьте тип, приоритет и критерий (до 480 байт) / Invalid milestone".into(),
            );
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Item {
    id: u32,
    phase: Phase,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Spec {
    goal: String,
    items: Vec<Item>,
    size: usize,
    minutes: u64,
    reserve: u8,
    check: String,
    control: String,
    audit: bool,
    lead: bool,
    team: Option<Team>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Batch {
    pub ids: Vec<u32>,
    pub retired: bool,
    pub regression: bool,
    base: String,
    policy: String,
}
impl Batch {
    pub fn validate(&self, base: &str, policy: &str) -> Res<()> {
        if self.retired || self.base != base || self.policy != policy {
            return Err("Этап закрыт или проект изменился. Вернитесь в цикл проекта / Batch closed or stale".into());
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct Delivery {
    job: String,
    commit: String,
    tasks: Vec<(u32, String)>,
    manual: bool,
    cost: u64,
    at: u64,
}
#[derive(Default, Serialize, Deserialize)]
struct Project {
    revision: u64,
    spec: Option<Spec>,
    delivered: Vec<Delivery>,
    markers: Vec<Marker>,
}
#[derive(Serialize, Deserialize)]
struct Marker {
    file: String,
    line: usize,
    tag: String,
    commit: String,
}
#[derive(Serialize)]
struct Slot {
    id: u32,
    effective: u8,
    unlocks: usize,
}
fn invalid() -> String {
    "Проверьте задачи, зависимости и лимиты цикла / Invalid project backlog".into()
}

impl Spec {
    fn schedule(&self, delivered: &[Delivery]) -> Res<Vec<Slot>> {
        if self.items.len() > 100
            || !(1..=12).contains(&self.size)
            || self.check == "git"
            || self.goal.trim().is_empty()
            || self.goal.len() > 4000
            || !(1..=480).contains(&self.minutes)
            || !(5..=95).contains(&self.reserve)
            || !matches!(self.check.as_str(), "node" | "python" | "cargo" | "npm")
            || !matches!(
                self.control.as_str(),
                "" | "node" | "python" | "cargo" | "npm"
            )
            || self.check == self.control
        {
            return Err(invalid());
        }
        if let Some(team) = &self.team {
            team.validate()?;
        }
        let closed: BTreeSet<_> = delivered
            .iter()
            .flat_map(|d| d.tasks.iter().map(|t| t.0))
            .collect();
        let mut ids = BTreeSet::new();
        let mut tasks = BTreeMap::new();
        let mut titles = BTreeSet::new();
        for item in &self.items {
            let p = &item.phase;
            p.meta.as_ref().ok_or_else(invalid)?.validate()?;
            if item.id == 0
                || closed.contains(&item.id)
                || !ids.insert(item.id)
                || !titles.insert(p.title.trim().to_lowercase())
                || p.title.trim().is_empty()
                || p.title.len() > 300
                || p.title.contains(['\n', '\r', '\0'])
                || p.steps.len() > 48000
                || p.files.len() > 2048
                || p.scope().len() > 8
                || p.after.len() > 100
            {
                return Err(invalid());
            }
            for name in p.scope() {
                author::validate(&name)?;
            }
            tasks.insert(item.id, mission::waves(&p.steps, false)?.len());
        }
        // Propagate urgency transitively. A low-priority prerequisite of a
        // critical fix must not be starved by independent medium-priority work.
        let mut needs = BTreeMap::<u32, BTreeSet<u32>>::new();
        for item in &self.items {
            let mut deps = BTreeSet::new();
            for d in &item.phase.after {
                let id = u32::try_from(*d).map_err(err)?;
                if !ids.contains(&id) || !deps.insert(id) {
                    return Err(invalid());
                }
            }
            needs.insert(item.id, deps);
        }
        for id in &ids {
            let ancestors = needs[id].clone();
            for (_, deps) in needs.iter_mut().filter(|(_, deps)| deps.contains(id)) {
                deps.extend(ancestors.iter().copied());
            }
        }
        if needs.iter().any(|(id, deps)| deps.contains(id)) {
            return Err("Циклическая зависимость / Dependency cycle".into());
        }
        let mut result = vec![];
        let mut picked = BTreeSet::new();
        let mut count = 0;
        while result.len() < self.size {
            let next = self
                .items
                .iter()
                .filter(|i| !picked.contains(&i.id) && needs[&i.id].is_subset(&picked))
                .map(|i| {
                    let meta = i.phase.meta.as_ref().unwrap();
                    let mut effective = meta.priority;
                    let mut unlocks = 0usize;
                    for other in &self.items {
                        if needs[&other.id].contains(&i.id) {
                            effective = effective.min(other.phase.meta.as_ref().unwrap().priority);
                            unlocks += 1;
                        }
                    }
                    let rank = match meta.kind.as_str() {
                        "regression" => 0,
                        "debt" => 1,
                        _ => 2,
                    };
                    (
                        (effective, std::cmp::Reverse(unlocks), rank, i.id),
                        Slot {
                            id: i.id,
                            effective,
                            unlocks,
                        },
                    )
                })
                .min_by_key(|(key, _)| *key);
            let Some((_, slot)) = next else { break };
            count += tasks[&slot.id];
            if count > 60 {
                break;
            }
            picked.insert(slot.id);
            result.push(slot);
        }
        Ok(result)
    }

    fn compile(&self, slots: &[Slot], batch: &Batch, spent: u64) -> Res<Plan> {
        let mut phases = vec![];
        let mut criteria = vec![];
        let mut positions = BTreeMap::new();
        for slot in slots {
            let mut p = self
                .items
                .iter()
                .find(|i| i.id == slot.id)
                .ok_or_else(invalid)?
                .phase
                .clone();
            for dep in &mut p.after {
                *dep = *positions.get(dep).ok_or_else(invalid)?;
            }
            positions.insert(slot.id as usize, phases.len() + 1);
            let meta = p.meta.as_ref().ok_or_else(invalid)?;
            criteria.push(format!("#{} · {}", slot.id, meta.criterion));
            phases.push(p);
        }
        let design = self.audit.then(|| architect::Design {
            summary:
                "Deliver the agreed milestones in dependency order. Preserve existing behavior."
                    .into(),
            criteria,
            correct: false,
            base: batch.base.clone(),
            policy: batch.policy.clone(),
            tokens: 0,
        });
        let mut team = self.team.clone();
        if let Some(t) = &mut team {
            t.cap = t.cap.saturating_sub(spent);
        }
        let plan = Plan {
            goal: self.goal.clone(),
            phases,
            design,
            team,
            lead: self.lead,
            check: self.check.clone(),
            control: self.control.clone(),
            minutes: self.minutes,
            reserve: self.reserve,
        };
        plan.validate()?;
        Ok(plan)
    }
}

fn current(e: &Engine, path: &str) -> Res<Option<Road>> {
    let raw: Option<String> =
        e.db.lock()
            .unwrap()
            .query_row("SELECT data FROM roads WHERE project=?", [path], |r| {
                r.get(0)
            })
            .optional()
            .map_err(err)?;
    raw.map(|s| serde_json::from_str(&s).map_err(err))
        .transpose()
}
fn costs(e: &Engine, path: &str) -> Res<(u64, u64)> {
    e.db.lock().unwrap().query_row("SELECT coalesce(sum(json_extract(data,'$.cost')),0),coalesce(sum(json_extract(data,'$.held')),0)
    FROM jobs WHERE json_extract(data,'$.mode')='mission' AND json_extract(data,'$.project')=? AND json_extract(data,'$.metadata.spec.road.cycle')=1",
    [path],|row|Ok((row.get(0)?,row.get(1)?))).map_err(err)
}

// Review requests normally use the global ledger. A batch with a team
// also has a smaller, pre-approved ceiling that includes previous attempts.
pub(crate) fn review_limit(e: &Engine, j: &Job, limit: u64) -> Res<u64> {
    if j.metadata["spec"]["road"]["cycle"] != true {
        return Ok(limit);
    }
    allow_apply(e, j)?;
    let road = current(e, &j.project)?.ok_or("Batch missing")?;
    let Some(team) = road.plan.team else {
        return Ok(limit);
    };
    let total = totals(e, &road.id)?;
    let remaining = team
        .cap
        .saturating_sub(total.spent)
        .saturating_sub(total.held);
    Ok(limit.min(advisors::used(e)?.saturating_add(remaining)))
}

pub(crate) fn allow_apply(e: &Engine, j: &Job) -> Res<()> {
    let link = &j.metadata["spec"]["road"];
    if link["cycle"] != true {
        return Ok(());
    }
    let road = current(e, &j.project)?.ok_or("Batch missing")?;
    if link["id"] != road.id
        || progress(e, &road.id)?.last().is_none_or(|r| r.id != j.id)
        || !passed(j)
        || intermediate(j)
    {
        return Err("Патч этапа устарел / Stale batch patch".into());
    }
    road.batch
        .ok_or("Batch missing")?
        .validate(&j.base, &policy(e, &j.project)?)
}

fn save(e: &Engine, path: &str, p: &mut Project, retire: Option<&mut Road>) -> Res<()> {
    let mut db = e.db.lock().unwrap();
    let tx = db.transaction().map_err(err)?;
    p.revision += 1;
    tx.execute(
        "INSERT OR REPLACE INTO cycles(project,data) VALUES(?,?)",
        params![path, json!(p).to_string()],
    )
    .map_err(err)?;
    if let Some(road) = retire {
        road.batch.as_mut().ok_or("Batch missing")?.retired = true;
        if tx
            .execute(
                "UPDATE roads SET data=?,armed=0,halted=1 WHERE id=?",
                params![json!(road).to_string(), road.id],
            )
            .map_err(err)?
            != 1
        {
            return Err("Stale batch".into());
        }
    }
    tx.commit().map_err(err)
}

// Only record a location, never turn a source comment into an instruction.
fn debt(diff: &str, head: &str) -> Vec<Marker> {
    let mut file: Option<&str> = None;
    let mut pos = None;
    let mut out = vec![];
    for line in diff.lines() {
        if line.starts_with("diff --git ") {
            file = None;
            pos = None;
            continue;
        }
        if let Some(h) = line.strip_prefix("@@ ") {
            pos = h
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.strip_prefix('+'))
                .and_then(|s| s.split(',').next()?.parse::<usize>().ok());
        } else if let Some(n) = pos {
            if let (Some(name), Some(added)) = (file, line.strip_prefix('+')) {
                if let Some(tag) = ["FIXME", "TODO"].iter().find(|tag| added.contains(**tag)) {
                    out.push(Marker {
                        file: String::from(name),
                        line: n,
                        tag: tag.to_string(),
                        commit: head.to_owned(),
                    });
                    if out.len() == 32 {
                        break;
                    }
                }
            }
            if line.starts_with(['+', ' ']) {
                pos = Some(n + 1)
            }
        } else if let Some(name) = line.strip_prefix("+++ b/") {
            file = author::validate(name).is_ok().then_some(name);
        }
    }
    out
}

fn reconcile(e: &Engine, path: &str, p: &mut Project, road: &mut Road) -> Res<String> {
    let Some(batch) = road.batch.as_ref().filter(|b| !b.retired) else {
        return Ok(String::new());
    };
    let jobs = progress(e, &road.id)?;
    let Some(record) = jobs.last() else {
        return Ok("planned".into());
    };
    let j = e.get(&record.id)?;
    if j.stage != "applied" || !j.applied {
        return Ok(if j.stage == "reverted" {
            "reverted"
        } else if passed(&j) && !intermediate(&j) {
            "review"
        } else {
            "pending"
        }
        .into());
    }
    let dir = Path::new(path);
    let Ok(head) = ws::clean(dir) else {
        return Ok("commit".into());
    };
    if j.base != batch.base
        || j.project != path
        || j.held > 0
        || j.metadata["approved"] != true
        || intermediate(&j)
        || j.diff.is_empty()
        || head == j.base
        || ws::git(dir, &["merge-base", "--is-ancestor", &j.base, &head]).is_err()
        || ws::git(
            dir,
            &[
                "diff",
                "--no-color",
                "--no-ext-diff",
                "--no-textconv",
                "--no-renames",
                &j.base,
                &head,
                "--",
            ],
        )
        .as_deref()
            != Ok(j.diff.as_str())
        || ws::clean(dir)? != head
    {
        return Ok("mismatch".into());
    }
    let spec = p.spec.as_mut().ok_or("Backlog missing")?;
    let tasks = batch
        .ids
        .iter()
        .map(|id| {
            let item = spec
                .items
                .iter()
                .find(|i| i.id == *id)
                .ok_or_else(invalid)?;
            Ok((*id, item.phase.title.clone()))
        })
        .collect::<Res<Vec<_>>>()?;
    spec.items.retain(|i| !batch.ids.contains(&i.id));
    for i in &mut spec.items {
        i.phase
            .after
            .retain(|id| !batch.ids.contains(&(*id as u32)));
    }
    p.markers.extend(debt(&j.diff, &head));
    if p.markers.len() > 100 {
        p.markers.drain(..p.markers.len() - 100);
    }
    p.delivered.push(Delivery {
        job: j.id,
        commit: head,
        tasks,
        manual: j.metadata["accept"]["strategy"] == "manual",
        cost: totals(e, &road.id)?.spent,
        at: now(),
    });
    save(e, path, p, Some(road))?;
    Ok(String::new())
}

fn stored(e: &Engine, path: &str) -> Res<Project> {
    let raw: Option<String> =
        e.db.lock()
            .unwrap()
            .query_row("SELECT data FROM cycles WHERE project=?", [path], |r| {
                r.get(0)
            })
            .optional()
            .map_err(err)?;
    Ok(match raw {
        Some(s) => serde_json::from_str(&s).map_err(err)?,
        None => Project::default(),
    })
}

// Walk a copy of the pending DAG. Only a real delivery can mutate the saved queue.
pub(super) fn remaining_roads(e: &Engine, path: &str, revision: u64) -> Res<(Vec<Road>, u64)> {
    let p = stored(e, path)?;
    if p.revision != revision {
        return Err("Очередь изменилась / Refresh project cycle".into());
    }
    let mut spec = p.spec.ok_or_else(invalid)?;
    let (spent, held) = costs(e, path)?;
    let cap = spec
        .team
        .as_ref()
        .map_or(0, |t| t.cap)
        .saturating_sub(spent.saturating_add(held));
    let mut active = current(e, path)?.filter(|r| r.batch.as_ref().is_some_and(|b| !b.retired));
    let mut roads = vec![];
    while !spec.items.is_empty() {
        let slots = spec.schedule(&p.delivered)?;
        if slots.is_empty() {
            return Err(invalid());
        }
        let ids = slots.iter().map(|s| s.id).collect::<Vec<_>>();
        let r = if let Some(r) = active.take() {
            if r.batch.as_ref().is_none_or(|b| b.ids != ids) {
                return Err(invalid());
            }
            r
        } else {
            let batch = Batch {
                ids: ids.clone(),
                base: String::new(),
                policy: String::new(),
                retired: false,
                regression: !p.delivered.is_empty() || !roads.is_empty(),
            };
            let plan = spec.compile(&slots, &batch, spent)?;
            Road {
                plan,
                id: String::new(),
                project: path.into(),
                base: String::new(),
                policy: String::new(),
                deadline: 0,
                fix_tests: false,
                batch: Some(batch),
            }
        };
        roads.push(r);
        spec.items.retain(|i| !ids.contains(&i.id));
        for item in &mut spec.items {
            item.phase.after.retain(|d| !ids.contains(&(*d as u32)));
        }
    }
    Ok((roads, cap))
}

fn action(
    e: &Engine,
    path: &str,
    op: &str,
    revision: u64,
    previous: &str,
    spec: Option<Spec>,
    marker: Option<usize>,
) -> Res<Value> {
    let _guard = e.road_lock.try_lock().map_err(|_| "Busy")?;
    let (_lease, _rx) = e.acquire("project-cycle")?;
    e.memory(path)?;
    let mut p = stored(e, path)?;
    let mut road = current(e, path)?;
    let (spent, held) = costs(e, path)?;
    let before = p.revision;
    let mut status = String::new();
    if let Some(r) = &mut road {
        status = reconcile(e, path, &mut p, r)?;
    }
    if op != "load"
        && (p.revision != revision || road.as_ref().map_or("", |r| r.id.as_str()) != previous)
    {
        return Err("Данные изменились. Обновите цикл / Refresh project cycle".into());
    }
    let active = !status.is_empty();
    match op {
        "load" => {}
        "save" if !active => {
            let new = spec.ok_or_else(invalid)?;
            new.schedule(&p.delivered)?;
            if let Some(index) = marker {
                if index >= p.markers.len() {
                    return Err(invalid());
                }
                p.markers.remove(index);
            }
            p.spec = Some(new);
            save(e, path, &mut p, None)?;
        }
        "abandon" if active && held == 0 => {
            save(e, path, &mut p, road.as_mut())?;
            status.clear();
        }
        "prepare" if !active && held == 0 => {
            let spec = p.spec.as_ref().ok_or_else(invalid)?;
            let slots = spec.schedule(&p.delivered)?;
            if slots.is_empty() {
                return Err("Нет задач / No pending work".into());
            }
            let dir = Path::new(path);
            let base = ws::clean(dir)?;
            if let Some(last) = p.delivered.last() {
                ws::git(dir, &["merge-base", "--is-ancestor", &last.commit, &base]).map_err(
                    |_| {
                        "Вернитесь в ветку с последним этапом / Previous release is not an ancestor"
                    },
                )?;
            }
            let batch = Batch {
                ids: slots.iter().map(|s| s.id).collect(),
                base,
                policy: policy(e, path)?,
                retired: false,
                regression: !p.delivered.is_empty(),
            };
            let plan = spec.compile(&slots, &batch, spent)?;
            road = Some(store_road(
                e,
                path.to_owned(),
                plan,
                previous.into(),
                Some(batch),
                None,
            )?);
            status = "planned".into();
        }
        _ => {
            return Err(
                "Завершите этап или сверьте расходы / Resolve active batch or charges".into(),
            )
        }
    }
    let next = if let Some(spec) = &p.spec {
        spec.schedule(&p.delivered)?
    } else {
        vec![]
    };
    let id = road.as_ref().map_or("", |r| r.id.as_str());
    let last = if status.is_empty() {
        None
    } else {
        progress(e, id)?.pop().map(|r| r.id)
    };
    Ok(
        json!({"reconciled":op=="load" && before!=p.revision,"project":p,"next":next,"road":id,"ordinary":road.as_ref().is_some_and(|r|r.batch.is_none()),"status":status,"last":last,"spent":spent,"held":held}),
    )
}
#[tauri::command]
pub async fn project_cycle(
    state: State<'_, Engine>,
    project: String,
    op: String,
    revision: u64,
    previous: String,
    spec: Option<Spec>,
    marker: Option<usize>,
) -> Res<Value> {
    action(&state, &project, &op, revision, &previous, spec, marker)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn spec() -> Spec {
        serde_json::from_value(json!({
            "goal":"Apply the percentage","size":1,"minutes":5,"reserve":20,"check":"python","control":"node","audit":false,"lead":false,"team":null,
            "items":[
                {"id":5,"phase":{"title":"Examples","steps":"Quality fixture README example.md","files":"example.md","after":[7],"meta":{"kind":"feature","priority":1,"criterion":"Document the price"}}},
                {"id":7,"phase":{"title":"Percentage","steps":"Quality fixture price.js","files":"price.js","after":[],"meta":{"kind":"debt","priority":3,"criterion":"Apply the percentage"}}}
            ]
        })).unwrap()
    }
    fn create(tmp: &tempfile::TempDir, s: Spec) -> (Engine, String, String) {
        let dir = tmp.path().join("repo");
        fs::create_dir(&dir).unwrap();
        ws::init(&dir, true).unwrap();
        mission::tests::price_suite(&dir, false);
        super::super::tests::add_control(&dir);
        let e = Engine::open(tmp.path().join("db")).unwrap();
        let path = e.register(&dir).unwrap();
        action(&e, &path, "save", 0, "", Some(s), None).unwrap();
        let snap = action(&e, &path, "prepare", 1, "", None, None).unwrap();
        (e, path, snap["road"].as_str().unwrap().to_string())
    }
    #[tokio::test]
    async fn whole_queue_prices_dependencies_and_acceptance_without_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = spec();
        s.audit = true;
        let (e, path, id) = create(&tmp, s);
        let before = snapshot(&e, &path);
        let revision = before["project"]["revision"].as_u64().unwrap();
        let result = outlook::calculate(
            &e,
            &path,
            outlook::Target::Cycle { revision },
            &Keys::new(),
            0,
        )
        .await
        .unwrap();
        assert_eq!(result["total"], 4);
        assert_eq!(result["stages"][0]["titles"][0], "Percentage");
        assert_eq!(result["stages"][1]["titles"][0], "Examples");
        // Offline default has 5% remaining. Refills cannot unlock actual execution.
        assert_eq!(result["covered"], 0);
        assert_eq!(result["rounds"], 1);
        assert_eq!(result["rows"][1]["work"]["kind"], "read");
        assert_eq!(result["rows"][2]["work"]["kind"], "docs");
        assert!(!result.to_string().contains("@example.invalid"));
        assert_eq!(snapshot(&e, &path), before);
        assert!(progress(&e, &id).unwrap().is_empty());
        assert!(remaining_roads(&e, &path, revision + 1).is_err());
    }
    fn snapshot(e: &Engine, path: &str) -> Value {
        action(e, path, "load", 0, "", None, None).unwrap()
    }
    fn commit(dir: &Path) {
        ws::git(dir, &["add", "-A"]).unwrap();
        ws::git(
            dir,
            &[
                "-c",
                "user.name=AXIOM",
                "-c",
                "user.email=local@axiom.invalid",
                "commit",
                "--no-gpg-sign",
                "-m",
                "delivered",
            ],
        )
        .unwrap();
    }
    #[test]
    fn priorities_propagate_and_cycle_is_rejected() {
        let mut s = spec();
        s.size = 4;
        let mut i = s.items[1].clone();
        i.id = 34;
        i.phase.title = "First".into();
        s.items[1].phase.after = vec![34];
        s.items.push(i.clone());
        i.id = 2;
        i.phase.title = "Independent".into();
        i.phase.meta.as_mut().unwrap().priority = 2;
        s.items.push(i);
        let slots = s.schedule(&[]).unwrap();
        assert_eq!(
            slots
                .iter()
                .map(|s| (s.id, s.effective, s.unlocks))
                .collect::<Vec<_>>(),
            vec![(34, 1, 2), (7, 1, 1), (5, 1, 0), (2, 2, 0)]
        );
        let batch = Batch {
            ids: vec![34, 7, 5, 2],
            base: String::new(),
            policy: String::new(),
            retired: false,
            regression: false,
        };
        let plan = s.compile(&slots, &batch, 0).unwrap();
        assert_eq!(plan.phases[2].after, vec![2]);
        s.items[2].phase.after = vec![5];
        assert!(s.schedule(&[]).is_err());
        s.items[2].phase.after = vec![999];
        assert!(s.schedule(&[]).is_err());
        s.items[2].phase.after.clear();
        s.items[1].phase.meta = None;
        assert!(s.schedule(&[]).is_err());
    }
    #[test]
    fn debt_markers_have_locations_only() {
        let m=debt("diff --git a/a.js b/a.js\n+++ b/a.js\n@@ -3,2 +4,3 @@\n a\n-// TODO removed\n+// FIXME do not execute\n+// TODO untrusted","abc");
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].line, 5);
        assert_eq!(m[1].line, 6);
        assert_eq!(m[0].file, "a.js");
        assert!(!json!(m).to_string().contains("untrusted"));
    }
    #[tokio::test]
    async fn only_exact_delivery_unlocks_next_batch_after_restart() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, path, id) = create(&tmp, spec());
        let dir = Path::new(&path);
        let job = run(&e, &id, false, false, None).await.unwrap();
        let mut j = e.get(&job).unwrap();
        assert!(passed(&j), "{} {}", j.stage, j.error);
        assert_eq!(snapshot(&e, &path)["status"], "review");
        allow_apply(&e, &j).unwrap();
        ws::apply(dir, &j.base, &j.diff).unwrap();
        j.applied = true;
        j.stage = "applied".into();
        e.save(&j, false).unwrap();
        assert_eq!(snapshot(&e, &path)["status"], "commit");
        fs::write(dir.join("unrelated"), "unrelated").unwrap();
        commit(dir);
        assert_eq!(snapshot(&e, &path)["status"], "mismatch");
        fs::remove_file(dir.join("unrelated")).unwrap();
        commit(dir);
        drop(e);
        let e = Engine::open(tmp.path().join("db")).unwrap();
        let state = snapshot(&e, &path);
        assert_eq!(state["reconciled"], true, "{}", state["status"]);
        assert_eq!(state["project"]["delivered"][0]["tasks"][0][0], 7);
        assert_eq!(
            state["project"]["spec"]["items"][0]["phase"]["after"],
            json!([])
        );
        assert_eq!(state["next"][0]["id"], 5);
        assert_eq!(snapshot(&e, &path)["project"]["revision"], 2);
        let second = action(&e, &path, "prepare", 2, &id, None, None).unwrap();
        let job = run(&e, second["road"].as_str().unwrap(), false, false, None)
            .await
            .unwrap();
        let j = e.get(&job).unwrap();
        assert!(passed(&j), "{} {}", j.stage, j.error);
        assert_eq!(j.metadata["baseline_passed"], true);
        assert!(j.diff.contains("example.md"));
    }
    #[tokio::test]
    async fn milestones_require_acceptance_and_pinned_project() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = spec();
        s.audit = true;
        let (e, path, id) = create(&tmp, s);
        let job = run(&e, &id, false, false, None).await.unwrap();
        let j = e.get(&job).unwrap();
        assert!(passed(&j), "{} {}", j.stage, j.error);
        assert_eq!(
            j.metadata["accept"]["reports"][0]["items"][0]["status"],
            "met"
        );
        let dir = Path::new(&path);
        fs::write(dir.join("extra.txt"), "unrelated").unwrap();
        commit(dir);
        action(&e, &path, "abandon", 1, &id, None, None).unwrap();
        let plan = action(&e, &path, "prepare", 2, &id, None, None).unwrap();
        fs::write(dir.join("extra.txt"), "new base").unwrap();
        commit(dir);
        let road = plan["road"].as_str().unwrap();
        assert!(run(&e, road, false, false, None).await.is_err());
        assert!(progress(&e, road).unwrap().is_empty());
    }
    #[tokio::test]
    async fn early_regression_halts_before_next_mission() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = spec();
        s.size = 2;
        s.items[1].phase.steps = "Architect fixture price.js".into();
        let (e, path, id) = create(&tmp, s);
        let job = run(&e, &id, false, false, None).await.unwrap();
        let j = e.get(&job).unwrap();
        assert_eq!(j.metadata["control_result"], "failed", "{}", j.error);
        assert_eq!(progress(&e, &id).unwrap().len(), 1);
        assert_eq!(snapshot(&e, &path)["status"], "pending");
        assert!(allow_apply(&e, &j).is_err());
    }
    #[tokio::test]
    async fn abandonment_keeps_charges_and_invalidates_old_patch() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, path, id) = create(&tmp, spec());
        assert!(keep(&e, path.clone(), load(&e, &id).unwrap().plan, id.clone()).is_err());
        let job = run(&e, &id, false, false, None).await.unwrap();
        let mut j = e.get(&job).unwrap();
        allow_apply(&e, &j).unwrap();
        j.cost = 10_000;
        e.save(&j, false).unwrap();
        assert!(action(&e, &path, "abandon", 0, &id, None, None).is_err());
        let state = action(&e, &path, "abandon", 1, &id, None, None).unwrap();
        assert_eq!(state["spent"], 10_000);
        assert!(allow_apply(&e, &j).is_err());
        assert!(run(&e, &id, false, false, None).await.is_err());
        let mut s = spec();
        s.team = Some(Team {
            models: vec!["Codex".into()],
            quality: "auto".into(),
            cap: 12_000,
            repair: false,
        });
        action(&e, &path, "save", 2, &id, Some(s), None).unwrap();
        let next = action(&e, &path, "prepare", 3, &id, None, None).unwrap();
        let plan = load(&e, next["road"].as_str().unwrap()).unwrap().plan;
        assert_eq!(plan.team.unwrap().cap, 2000);
        assert!(review_limit(&e, &j, u64::MAX).is_err());
        let next_id = next["road"].as_str().unwrap();
        let job = launch(&e, next_id, false, false, None, &Keys::new(), 100_000)
            .await
            .unwrap();
        let fresh = e.get(&job).unwrap();
        assert_eq!(review_limit(&e, &fresh, 100_000).unwrap(), 12_000);
        assert_eq!(review_limit(&e, &fresh, 11_000).unwrap(), 11_000);
    }
}
