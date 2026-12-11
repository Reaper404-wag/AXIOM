//! Project-local map of definitions and likely references, rebuilt from the incremental index.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Debug)]
pub struct Map {
    files: BTreeMap<String, Doc>,
    edges: BTreeMap<String, BTreeMap<String, String>>,
}
#[derive(Default, Debug)]
struct Doc {
    symbols: Vec<(String, usize)>,
    // Search text lives in SQLite. Retain only identifiers that refer to unique declarations.
}
#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Match {
    pub name: String,
    pub source: String,
    pub symbol: String,
    pub line: usize,
    pub related: Vec<String>,
}
fn words(v: &str) -> impl Iterator<Item = &str> {
    v.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| w.len() >= 3 && w.len() <= 96)
}
fn ignored(v: &str) -> bool {
    matches!(
        v,
        "new"
            | "get"
            | "set"
            | "run"
            | "main"
            | "use"
            | "self"
            | "init"
            | "test"
            | "file"
            | "src"
            | "index"
            | "lib"
            | "default"
            | "from"
            | "name"
            | "the"
            | "and"
            | "для"
            | "или"
            | "function"
            | "class"
            | "value"
            | "app"
            | "data"
            | "mod"
            | "config"
            | "error"
            | "result"
    )
}
fn kind(name: &str) -> &'static str {
    let n = name.to_lowercase();
    if n.ends_with(".md") || n.contains("docs/") {
        "docs"
    } else if n.contains("tests/")
        || n.contains("test/")
        || n.contains(".test.")
        || n.contains(".spec.")
        || n.contains("test_")
        || n.contains("_test.")
    {
        "tests"
    } else {
        "code"
    }
}
pub fn intent(task: &str) -> &'static str {
    let lower = task.to_lowercase();
    if [
        "документ",
        "readme",
        "documentation",
        "docs/",
        "инструкц",
        "описани",
    ]
    .iter()
    .any(|k| lower.contains(k))
    {
        "docs"
    } else if ["тест", "test", "spec."].iter().any(|k| lower.contains(k)) {
        "tests"
    } else {
        "code"
    }
}

impl Map {
    pub fn build(e: &Engine, path: &str) -> Res<Self> {
        let db = Connection::open(e.home.join("axiom.db")).map_err(err)?;
        let mut map = Self::default();
        let mut owners: BTreeMap<String, Option<String>> = BTreeMap::new();
        let mut q = db
            .prepare("SELECT name,outline FROM docs WHERE project=? ORDER BY name")
            .map_err(err)?;
        let mut rows = q.query([path]).map_err(err)?;
        while let Some(row) = rows.next().map_err(err)? {
            let name: String = row.get(0).map_err(err)?;
            let outline: String = row.get(1).map_err(err)?;
            let mut doc = Doc::default();
            for pair in outline.split_whitespace() {
                let Some((line, symbol)) = pair.split_once(':') else {
                    continue;
                };
                let Ok(line) = line.parse::<usize>() else {
                    continue;
                };
                if symbol.len() < 3 || ignored(&symbol.to_lowercase()) {
                    continue;
                }
                doc.symbols.push((symbol.to_owned(), line));
                owners
                    .entry(symbol.to_owned())
                    .and_modify(|v| {
                        if v.as_deref() != Some(&name) {
                            *v = None
                        }
                    })
                    .or_insert(Some(name.clone()));
            }
            map.files.insert(name, doc);
        }
        let mut q = db
            .prepare("SELECT name,body FROM fragments WHERE project=? ORDER BY name")
            .map_err(err)?;
        let mut rows = q.query([path]).map_err(err)?;
        while let Some(row) = rows.next().map_err(err)? {
            let name: String = row.get(0).map_err(err)?;
            let text: String = row.get(1).map_err(err)?;
            if kind(&name) == "docs" {
                continue;
            }
            let mut found = BTreeSet::new();
            for token in words(&text) {
                let Some(Some(owner)) = owners.get(token) else {
                    continue;
                };
                if owner == &name || !found.insert(owner) {
                    continue;
                }
                for (from, to) in [(&name, owner), (owner, &name)] {
                    let links = map.edges.entry(from.clone()).or_default();
                    if links.len() < 64 {
                        links.insert(to.clone(), token.into());
                    }
                }
                if found.len() >= 32 {
                    break;
                }
            }
        }
        Ok(map)
    }
    pub fn linked(&self, a: &str, b: &str) -> bool {
        a == b
            || self.edges.get(a).is_some_and(|m| m.contains_key(b))
            || self.edges.get(b).is_some_and(|m| m.contains_key(a))
    }
    pub fn rank(&self, e: &Engine, path: &str, task: &str) -> Res<Vec<Match>> {
        let query = task.replace('\\', "/").to_lowercase();
        let tokens: BTreeSet<_> = words(&query).filter(|w| !ignored(w)).collect();
        let paths: BTreeSet<_> = query
            .split(|c: char| !(c.is_alphanumeric() || "_-/.".contains(c)))
            .map(|s| s.trim_matches('.').trim_start_matches('/'))
            .filter(|n| n.contains('.'))
            .collect();
        let category = intent(task);
        let mut ranks = Vec::new();
        let hits = context::search(e, path, task)?;
        let by_name: BTreeMap<_, _> = hits
            .iter()
            .enumerate()
            .filter_map(|(i, v)| Some((v["name"].as_str()?, 28 - i)))
            .collect();
        for (name, doc) in &self.files {
            let lower = name.to_lowercase();
            let file = lower.rsplit('/').next().unwrap_or("");
            let stem = file.split('.').next().unwrap_or("");
            let (mut score, mut source) = (0, "text");
            let (mut symbol, mut line) = (String::new(), 0);
            if paths.contains(lower.as_str()) {
                score = 1200;
                source = "path"
            } else if paths.contains(file) {
                score = 900;
                source = "filename"
            } else if let Some((s, l)) = doc
                .symbols
                .iter()
                .find(|(s, _)| tokens.contains(s.to_lowercase().as_str()))
            {
                score = 600;
                source = "definition";
                symbol = s.clone();
                line = *l;
            } else if tokens.contains(stem) && !ignored(stem) {
                score = 240;
                source = "stem"
            }
            let text_score = by_name.get(name.as_str()).copied().unwrap_or(0);
            score += text_score;
            if category == kind(name) && category != "code" {
                score += if source == "text" && text_score > 0 {
                    650
                } else {
                    60
                }
            }
            if score == 0 || (text_score == 0 && source == "text") {
                continue;
            }
            let related = self
                .edges
                .get(name)
                .into_iter()
                .flatten()
                .take(6)
                .map(|(n, s)| format!("{n} · {s}"))
                .collect();
            ranks.push((
                score,
                Match {
                    name: name.clone(),
                    source: source.into(),
                    symbol,
                    line,
                    related,
                },
            ));
        }
        ranks.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.name.cmp(&b.1.name)));
        // Preserve all explicit paths (up to one beyond the scope limit) for routing.
        Ok(ranks.into_iter().take(9).map(|(_, m)| m).collect())
    }
}
