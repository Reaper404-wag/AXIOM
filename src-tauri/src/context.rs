use super::*;
use std::collections::BTreeSet;
use tree_sitter::{Language, Node, Parser};

fn language(path: &str) -> Option<Language> {
    Some(match path.rsplit('.').next()? {
        "rs" => tree_sitter_rust::LANGUAGE.into(),
        "ts" => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        "tsx" => tree_sitter_typescript::LANGUAGE_TSX.into(),
        "py" => tree_sitter_python::LANGUAGE.into(),
        "js" | "jsx" | "mjs" => tree_sitter_javascript::LANGUAGE.into(),
        _ => return None,
    })
}
fn outline(name: &str, text: &str) -> String {
    fn walk(n: Node, text: &str, items: &mut Vec<String>, depth: u32) {
        if depth > 16 || items.len() >= 100 {
            return;
        }
        if matches!(
            n.kind(),
            "function_item"
                | "function_declaration"
                | "function_definition"
                | "class_declaration"
                | "class_definition"
                | "method_definition"
                | "struct_item"
                | "enum_item"
                | "trait_item"
                | "interface_declaration"
                | "type_alias_declaration"
                | "variable_declarator"
        ) {
            if let Some(node) = n.child_by_field_name("name") {
                if let Ok(value) = node.utf8_text(text.as_bytes()) {
                    items.push(format!(
                        "{}:{}",
                        node.start_position().row + 1,
                        value.chars().take(80).collect::<String>()
                    ))
                }
            }
        }
        let mut cur = n.walk();
        for c in n.named_children(&mut cur) {
            walk(c, text, items, depth + 1)
        }
    }
    let mut p = Parser::new();
    let Some(l) = language(name) else {
        return String::new();
    };
    if p.set_language(&l).is_err() {
        return String::new();
    }
    let mut items = vec![];
    if let Some(tree) = p.parse(text, None) {
        walk(tree.root_node(), text, &mut items, 0)
    }
    items.join(" ")
}

pub fn refresh(state: &Engine, path: &str) -> Res<Value> {
    state.memory(path)?;
    let dir = Path::new(path);
    let mut seen = BTreeSet::new();
    let mut bytes = 0;
    let mut hits = 0;
    let mut changed = 0;
    let mut skipped = 0;
    let mut db = Connection::open(state.home.join("axiom.db")).map_err(err)?;
    db.busy_timeout(std::time::Duration::from_secs(10))
        .map_err(err)?;
    for name in ws::files(dir)? {
        if bytes > 32_000_000
            || seen.len() >= 5000
            || !matches!(
                name.rsplit('.').next(),
                Some(
                    "rs" | "ts"
                        | "tsx"
                        | "js"
                        | "jsx"
                        | "mjs"
                        | "vue"
                        | "go"
                        | "py"
                        | "cpp"
                        | "kt"
                        | "java"
                        | "html"
                        | "css"
                        | "md"
                        | "cs"
                        | "c"
                        | "h"
                        | "json"
                        | "yaml"
                        | "yml"
                        | "toml"
                        | "sql"
                        | "rb"
                        | "php"
                        | "swift"
                        | "svelte"
                )
            )
            || name.ends_with("-lock.json")
            || name.contains(".min.")
        {
            skipped += 1;
            continue;
        }
        let Ok(body) = ws::read(dir, &name) else {
            skipped += 1;
            continue;
        };
        if body.len() > 180000 || body.contains('\0') {
            skipped += 1;
            continue;
        }
        let hash = editor::digest(body.as_bytes());
        bytes += body.len();
        seen.insert(name.clone());
        let exists: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM docs WHERE project=? AND name=? AND hash=?)",
                params![path, name, hash],
                |r| r.get(0),
            )
            .map_err(err)?;
        if exists {
            hits += 1;
            continue;
        }
        let map = outline(&name, &body);
        let tx = db.transaction().map_err(err)?;
        tx.execute(
            "INSERT OR REPLACE INTO docs VALUES(?,?,?,?)",
            params![path, name, hash, map],
        )
        .map_err(err)?;
        tx.execute(
            "DELETE FROM fragments WHERE project=? AND name=?",
            params![path, name],
        )
        .map_err(err)?;
        tx.execute(
            "INSERT INTO fragments VALUES(?,?,?)",
            params![path, name, body],
        )
        .map_err(err)?;
        tx.commit().map_err(err)?;
        changed += 1;
    }
    let names = {
        let mut q = db
            .prepare("SELECT name FROM docs WHERE project=?")
            .map_err(err)?;
        let rows = q
            .query_map([path], |r| r.get::<_, String>(0))
            .map_err(err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(err)?
    };
    let tx = db.transaction().map_err(err)?;
    for old in names.iter().filter(|n| !seen.contains(*n)) {
        tx.execute(
            "DELETE FROM docs WHERE project=? AND name=?",
            params![path, old],
        )
        .map_err(err)?;
        tx.execute(
            "DELETE FROM fragments WHERE project=? AND name=?",
            params![path, old],
        )
        .map_err(err)?;
    }
    tx.commit().map_err(err)?;
    Ok(json!({"files":seen.len(),"bytes":bytes,"hits":hits,"updated":changed,"skipped":skipped}))
}
#[tauri::command]
pub async fn index(state: State<'_, Engine>, path: String) -> Res<Value> {
    refresh(&state, &path)
}

fn terms(query: &str) -> String {
    query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 1 && w.len() < 90)
        .take(16)
        .map(|w| format!("\"{w}\"*"))
        .collect::<Vec<_>>()
        .join(" OR ")
}
pub fn search(state: &Engine, path: &str, query: &str) -> Res<Vec<Value>> {
    let pattern = terms(query);
    let db = state.db.lock().unwrap();
    let mut hits = Vec::new();
    if !pattern.is_empty() {
        let mut q=db.prepare("SELECT f.name,snippet(fragments,2,'','',' … ',16),d.outline,d.hash FROM fragments f JOIN docs d ON f.project=d.project AND f.name=d.name WHERE fragments MATCH ? AND f.project=? ORDER BY bm25(fragments,0,6,1) LIMIT 28").map_err(err)?;
        let rows = q
            .query_map(params![pattern, path], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })
            .map_err(err)?;
        for row in rows {
            let (name, snip, outline, hash) = row.map_err(err)?;
            if ws::read(Path::new(path), &name).is_ok_and(|s| editor::digest(s) == hash) {
                hits.push(json!({"name":name,"snippet":snip.chars().take(340).collect::<String>(),"outline":outline.chars().take(540).collect::<String>()}))
            }
        }
    }
    Ok(hits)
}
#[tauri::command]
pub fn lookup(state: State<'_, Engine>, path: String, query: String) -> Res<Vec<Value>> {
    search(&state, &path, &query)
}
pub fn skill_list(path: &str) -> Res<Vec<Value>> {
    let root = Path::new(path);
    let mut out = vec![];
    for folder in [".axiom/skills", ".agents/skills", ".claude/skills"] {
        let dir = root.join(folder);
        if !dir
            .canonicalize()
            .is_ok_and(|d| root.canonicalize().is_ok_and(|r| d.starts_with(r)))
        {
            continue;
        }
        if let Ok(entries) = fs::read_dir(dir) {
            for e in entries.flatten().take(80) {
                let name = e.file_name().to_string_lossy().to_string();
                let file = format!("{folder}/{name}/SKILL.md");
                if let Ok(body) = ws::read(root, &file) {
                    out.push(json!({"name":name,"file":file,"body":body.chars().take(6000).collect::<String>()}))
                }
            }
        }
    }
    Ok(out)
}
#[tauri::command]
pub fn skills(state: State<'_, Engine>, path: String) -> Res<Vec<Value>> {
    state.memory(&path)?;
    skill_list(&path)
}
pub fn notes(state: &Engine, path: &str) -> Res<Vec<Value>> {
    let db = state.db.lock().unwrap();
    let mut q=db.prepare("SELECT id,body,source,global,created FROM insights WHERE project=? OR global=1 ORDER BY id DESC LIMIT 100").map_err(err)?;
    let rows=q.query_map([path],|r|Ok(json!({"id":r.get::<_,i64>(0)?,"body":r.get::<_,String>(1)?,"source":r.get::<_,String>(2)?,"global":r.get::<_,bool>(3)?,"created":r.get::<_,i64>(4)?}))).map_err(err)?;
    rows.collect::<Result<_, _>>().map_err(err)
}
#[tauri::command]
pub fn insights(state: State<'_, Engine>, path: String) -> Res<Vec<Value>> {
    notes(&state, &path)
}
#[tauri::command]
pub fn learn(
    state: State<'_, Engine>,
    path: String,
    body: String,
    source: String,
    global: bool,
) -> Res<()> {
    state.memory(&path)?;
    if body.trim().is_empty() || body.len() > 4000 {
        return Err("1–4000 bytes".into());
    }
    if !source.is_empty() {
        let j = state.get(&source)?;
        if j.project != path || j.stage != "applied" {
            return Err("Only applied results".into());
        }
    } else if global {
        return Err("Select an applied result first".into());
    }
    state
        .db
        .lock()
        .unwrap()
        .execute(
            "INSERT INTO insights(project,body,source,global,created) VALUES(?,?,?,?,?)",
            params![path, body, source, global, now()],
        )
        .map_err(err)?;
    Ok(())
}
#[tauri::command]
pub fn forget(state: State<'_, Engine>, id: i64) -> Res<()> {
    state
        .db
        .lock()
        .unwrap()
        .execute("DELETE FROM insights WHERE id=?", [id])
        .map_err(err)?;
    Ok(())
}
pub fn package(
    state: &Engine,
    path: &str,
    task: &str,
    selected: &[String],
    extra: &str,
    depth: usize,
) -> Res<String> {
    let mut sections = Vec::new();
    let saved = notes(state, path)?;
    let mut ranked = saved
        .iter()
        .map(|n| {
            let s = n["body"].as_str().unwrap_or_default();
            let lowered = s.to_lowercase();
            let weight = task
                .to_lowercase()
                .split_whitespace()
                .filter(|w| w.len() > 2 && lowered.contains(w))
                .count();
            (weight, s)
        })
        .collect::<Vec<_>>();
    ranked.sort_by_key(|v| std::cmp::Reverse(v.0));
    for (_, note) in ranked.iter().filter(|(w, _)| *w > 0).take(3) {
        sections.push(format!("Prior experience (verify): {note}"))
    }
    if !selected.is_empty() {
        let available = skill_list(path)?;
        for file in selected.iter().take(3) {
            let s = available
                .iter()
                .find(|s| s["file"] == *file)
                .ok_or("Skill missing")?;
            sections.push(format!(
                "Selected skill {file}:\n{}",
                s["body"].as_str().unwrap_or_default()
            ))
        }
    }
    if !extra.is_empty() {
        sections.push(format!(
            "User-selected excerpt:\n{}",
            extra.chars().take(6000).collect::<String>()
        ))
    }
    for hit in search(state, path, task)?.iter().take(depth.min(10)) {
        sections.push(format!(
            "{} · {}",
            hit["name"].as_str().unwrap_or_default(),
            hit["outline"].as_str().unwrap_or_default()
        ))
    }
    Ok(sections.join("\n").chars().take(20000).collect())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn indexed() {
        let tmp = tempfile::tempdir().unwrap();
        let e = Engine::open(tmp.path().join("db")).unwrap();
        let folder = tmp.path().join("app");
        fs::create_dir(&folder).unwrap();
        let path = e.register(&folder).unwrap();
        fs::write(folder.join("core.rs"), "pub fn run_ax() {}").unwrap();
        fs::write(folder.join(".env.json"), "run_ax").unwrap();
        assert_eq!(refresh(&e, &path).unwrap()["updated"], 1);
        assert_eq!(refresh(&e, &path).unwrap()["hits"], 1);
        let hits = search(&e, &path, "run_ax").unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0]["outline"].as_str().unwrap().contains("run_ax"));
        fs::write(folder.join("core.rs"), "").unwrap();
        assert!(search(&e, &path, "run_ax").unwrap().is_empty());
    }
}
