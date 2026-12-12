//! Project-local, append-only architecture decisions. Only active rules enter prompts.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Rule {
    pub id: i64,
    pub text: String,
    pub protect: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    #[serde(flatten)]
    rule: Rule,
    why: String,
    previous: i64,
    retired: bool,
    created: u64,
}

pub fn init(db: &Connection) -> Res<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS architecture_log(
        id INTEGER PRIMARY KEY, project TEXT NOT NULL, previous INTEGER NOT NULL,
        rule TEXT NOT NULL, protect TEXT NOT NULL, why TEXT NOT NULL, retired INTEGER NOT NULL, created INTEGER NOT NULL);
        CREATE INDEX IF NOT EXISTS architecture_project ON architecture_log(project,id);").map_err(err)
}
fn history(db: &Connection, path: &str) -> Res<Vec<Entry>> {
    let mut q=db.prepare("SELECT id,rule,protect,why,previous,retired,created FROM architecture_log WHERE project=? ORDER BY id DESC").map_err(err)?;
    let rows = q
        .query_map([path], |r| {
            Ok(Entry {
                rule: Rule {
                    id: r.get(0)?,
                    text: r.get(1)?,
                    protect: r.get(2)?,
                },
                why: r.get(3)?,
                previous: r.get(4)?,
                retired: r.get(5)?,
                created: r.get(6)?,
            })
        })
        .map_err(err)?;
    rows.collect::<Result<_, _>>().map_err(err)
}
fn active(entries: &[Entry]) -> Vec<Rule> {
    let replaced: BTreeSet<_> = entries.iter().map(|x| x.previous).collect();
    entries
        .iter()
        .filter(|x| !x.retired && !replaced.contains(&x.rule.id))
        .map(|x| x.rule.clone())
        .collect()
}
pub fn rules(e: &Engine, path: &str) -> Res<Vec<Rule>> {
    Ok(active(&history(&e.db.lock().unwrap(), path)?))
}
#[derive(Deserialize)]
pub struct Edit {
    previous: i64,
    text: String,
    protect: String,
    why: String,
    retired: bool,
}
fn save(e: &Engine, path: &str, edit: Edit) -> Res<Vec<Entry>> {
    let (_lease, _rx) = e.acquire("architecture-edit")?;
    e.memory(path)?;
    let mut db = e.db.lock().unwrap();
    let tx = db.transaction().map_err(err)?;
    let entries = history(&tx, path)?;
    let mut text = edit.text.trim().to_owned();
    let why = edit.why.trim();
    let mut protect = edit.protect.trim().replace('\\', "/");
    if edit.retired || edit.previous != 0 {
        let old = entries
            .iter()
            .find(|x| x.rule.id == edit.previous)
            .ok_or("Unknown decision")?;
        if entries.iter().any(|x| x.previous == edit.previous) || old.retired && edit.retired {
            return Err("Версия изменилась / Refresh decisions".into());
        }
        if edit.retired {
            text = old.rule.text.clone();
            protect = old.rule.protect.clone();
        }
    }
    if text.is_empty() || text.len() > 1800 || why.len() > 3000 || text.contains('\0') {
        return Err("Проверьте текст решения / Invalid decision".into());
    }
    if !protect.is_empty() {
        protect = protect.strip_suffix('/').unwrap_or(&protect).to_owned();
        author::validate(&protect)?;
    }
    tx.execute("INSERT INTO architecture_log(project,previous,rule,protect,why,retired,created) VALUES(?,?,?,?,?,?,?)",params![path,edit.previous,text,protect,why,edit.retired,now()]).map_err(err)?;
    let result = history(&tx, path)?;
    let live = active(&result);
    if live.len() > 32 || goal("", &live).len() > 8000 {
        return Err("До 32 активных решений и 8 КБ правил / Decision limit".into());
    }
    tx.commit().map_err(err)?;
    Ok(result)
}
#[tauri::command]
pub fn decisions(state: State<'_, Engine>, path: String, edit: Option<Edit>) -> Res<Vec<Entry>> {
    if let Some(edit) = edit {
        return save(&state, &path, edit);
    }
    state.memory(&path)?;
    history(&state.db.lock().unwrap(), &path)
}
pub fn goal(task: &str, rules: &[Rule]) -> String {
    if rules.is_empty() {
        return task.to_owned();
    }
    format!("{task}\n\nApproved architecture decisions. Respect each rule. A nonempty protect path is read-only, including descendants.\n{}",json!(rules))
}
pub fn allow(rules: &[Rule], name: &str) -> Res<()> {
    let name = name.replace('\\', "/").to_lowercase();
    for r in rules.iter().filter(|r| !r.protect.is_empty()) {
        let p = r.protect.to_lowercase();
        if name == p || name.starts_with(&(p + "/")) {
            return Err(format!(
                "Решение #{} · путь защищён / Protected path · {}",
                r.id, r.protect
            ));
        }
    }
    Ok(())
}
pub fn check(e: &Engine, path: &str, diff: &str) -> Res<()> {
    if diff.is_empty() {
        return Ok(());
    }
    let live = rules(e, path)?;
    if live.iter().any(|r| !r.protect.is_empty()) {
        for name in ws::patch_paths(Path::new(path), diff)? {
            allow(&live, &name)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn change(previous: i64, retired: bool, protect: &str) -> Edit {
        Edit {
            previous,
            retired,
            text: "Keep API compatible".into(),
            protect: protect.into(),
            why: "local-only".into(),
        }
    }
    #[test]
    fn versioned_decisions_are_local_and_resume_from_retired() {
        let root = tempfile::tempdir().unwrap();
        let e = Engine::open(root.path().join("db")).unwrap();
        let path = e.register(root.path()).unwrap();
        let other = e.register(&root.path().join("other")).unwrap();
        assert!(save(&e, &path, change(0, false, "../bad")).is_err());
        let id = save(&e, &path, change(0, false, "src/api/")).unwrap()[0]
            .rule
            .id;
        let live = rules(&e, &path).unwrap();
        assert_eq!(live.len(), 1);
        assert!(!goal("work", &live).contains("local-only"));
        assert!(allow(&live, "Src\\API\\logic.ts").is_err());
        assert!(allow(&live, "src/api2/x").is_ok());
        assert!(rules(&e, &other).unwrap().is_empty());
        assert!(save(&e, &other, change(id, false, "")).is_err());
        let id2 = save(&e, &path, change(id, false, "src/domain")).unwrap()[0]
            .rule
            .id;
        assert!(save(&e, &path, change(id, true, "")).is_err());
        let id3 = save(&e, &path, change(id2, true, "")).unwrap()[0].rule.id;
        assert!(rules(&e, &path).unwrap().is_empty());
        assert_eq!(save(&e, &path, change(id3, false, "src")).unwrap().len(), 4);
        assert_eq!(rules(&e, &path).unwrap().len(), 1);
    }
    #[tokio::test]
    async fn new_decision_invalidates_approved_plan_and_scopes_are_checked_before_launch() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("sample");
        fs::create_dir(&dir).unwrap();
        ws::init(&dir, true).unwrap();
        let e = Engine::open(root.path().join("db")).unwrap();
        let path = e.register(&dir).unwrap();
        let mut s = mission::Spec {
            id: "10000000-0000-0000-0000-000000000033".into(),
            project: path.clone(),
            task: "Fix price.js".into(),
            check: "git".into(),
            reserve: 20,
            minutes: 1,
            ..Default::default()
        };
        let pool = ["Codex".into()];
        s.route = Some(router::propose(&e, &s, &pool, "").unwrap());
        save(&e, &path, change(0, false, "price.js")).unwrap();
        assert!(router::propose(&e, &s, &pool, "")
            .unwrap_err()
            .contains("Protected"));
        assert!(mission::begin(&e, s, Default::default())
            .await
            .unwrap_err()
            .contains("Recalculate"));
    }
    #[test]
    fn protected_git_paths_include_deletion_and_spaces() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("sample");
        fs::create_dir(&dir).unwrap();
        ws::init(&dir, true).unwrap();
        let e = Engine::open(root.path().join("db")).unwrap();
        let path = e.register(&dir).unwrap();
        let base = ws::clean(&dir).unwrap();
        fs::rename(dir.join("price.js"), dir.join("новая цена.js")).unwrap();
        let patch = ws::patch(&dir, &base).unwrap();
        let names = ws::patch_paths(&dir, &patch).unwrap();
        assert!(
            names.contains(&"price.js".to_string()) && names.contains(&"новая цена.js".to_string())
        );
        save(&e, &path, change(0, false, "PRICE.js")).unwrap();
        assert!(check(&e, &path, &patch).is_err());
    }
}
