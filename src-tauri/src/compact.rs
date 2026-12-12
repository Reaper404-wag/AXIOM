//! Deterministic excerpts for large file-scoped prompts. Retain the complete
//! source locally for uniqueness checks, cache invalidation and final edits.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub type Visible = BTreeMap<String, Vec<String>>;

pub struct Packet {
    pub body: String,
    pub visible: Visible,
    pub original: usize,
}

fn terms(s: &str) -> BTreeSet<String> {
    s.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|s| s.chars().count() >= 3 && s.len() <= 96)
        .map(str::to_lowercase)
        .filter(|s| {
            !matches!(
                s.as_str(),
                "the"
                    | "and"
                    | "return"
                    | "function"
                    | "const"
                    | "file"
                    | "for"
                    | "src"
                    | "fix"
                    | "test"
                    | "для"
                    | "файл"
                    | "исправь"
                    | "добавь"
                    | "измени"
                    | "что"
                    | "как"
            )
        })
        .take(128)
        .collect()
}

// Whole lines only. Never splice unrelated fragments into a synthetic file.
fn windows(text: &str, query: &BTreeSet<String>, limit: usize) -> Vec<(usize, String)> {
    let lines: Vec<_> = text.split_inclusive('\n').collect();
    let mut ranked = Vec::new();
    for (n, line) in lines.iter().enumerate() {
        let score = terms(line).intersection(query).count();
        if score > 0 {
            ranked.push((std::cmp::Reverse(score), n))
        }
    }
    if ranked.is_empty() {
        return vec![];
    }
    ranked.sort_unstable();
    let mut rows = BTreeSet::new();
    let mut bytes = 0;
    for (_, i) in ranked.into_iter().take(16) {
        if !rows.contains(&i) && bytes + lines[i].len() > limit {
            if rows.is_empty() {
                return vec![];
            }
            continue;
        }
        for r in 0..=14 {
            for n in [i.saturating_sub(r), i + r] {
                if n < lines.len() && !rows.contains(&n) && bytes + lines[n].len() <= limit {
                    rows.insert(n);
                    bytes += lines[n].len();
                }
            }
        }
    }
    if rows.is_empty() {
        return vec![];
    }
    for (n, line) in lines.iter().take(5).enumerate() {
        if !rows.contains(&n) && bytes + line.len() <= limit {
            rows.insert(n);
            bytes += line.len()
        }
    }
    let mut out: Vec<(usize, String)> = Vec::new();
    let mut prev = None;
    for n in rows {
        if prev != n.checked_sub(1) || out.is_empty() {
            out.push((n + 1, String::new()))
        }
        out.last_mut().unwrap().1.push_str(lines[n]);
        prev = Some(n)
    }
    out
}

pub fn packet(
    scope: &author::Scope,
    goal: &str,
    task: &str,
    excerpt: &str,
    enabled: bool,
) -> Packet {
    let full = author::prompt(scope, goal, task, excerpt);
    let original = full.len();
    let unchanged = || Packet {
        body: full.clone(),
        visible: Visible::new(),
        original,
    };
    if !enabled || original < 12000 {
        return unchanged();
    }
    let query = terms(&format!("{task}\n{goal}"));
    let mut visible = Visible::new();
    let mut files = BTreeMap::new();
    let limit = (14000 / scope.len().max(1)).clamp(2400, 8000);
    for (path, source) in scope {
        let text = source.as_ref().map(|s| s.replace("\r\n", "\n"));
        let mut value = json!(text);
        if let Some(raw) = text.as_deref().filter(|s| s.len() > limit + 1200) {
            let mut keywords = query.clone();
            for w in terms(path) {
                keywords.remove(&w);
            }
            let slices = windows(raw, &keywords, limit);
            if !slices.is_empty() {
                value = json!({"full_hash":editor::digest(raw),"fragments":slices.iter().map(|(line,text)|json!({"line":line,"text":text})).collect::<Vec<_>>()});
                visible.insert(
                    path.clone(),
                    slices.into_iter().map(|(_, text)| text).collect(),
                );
            }
        }
        files.insert(path, value);
    }
    if visible.is_empty() {
        return unchanged();
    }
    let instructions = full.rsplit_once('\n').unwrap().0;
    let body=format!("{instructions}\nSome files are partial. Each fragment has its first line and exact text. Edit only visible text within a single fragment. Do not copy line numbers or infer missing code. If insufficient, return no edits.\n{}",
        json!({"goal":goal,"task":task,"excerpt":excerpt,"files":files}));
    if body.len() * 10 > original * 9 {
        return unchanged();
    }
    Packet {
        body,
        original,
        visible,
    }
}

pub fn validate(visible: &mut Visible, path: &str, find: &str, replacement: &str) -> Res<()> {
    if let Some(parts) = visible.get_mut(path) {
        let Some(part) = parts.iter_mut().find(|p| p.contains(find)) else {
            return Err("Правка за пределами фрагмента / Edit outside visible context".into());
        };
        *part = part.replacen(find, replacement, 1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn excerpts_are_exact_and_unseen_changes_invalidate_cache() {
        let body = format!(
            "{}fn calculateTax() {{ 42 }}\n{}",
            "// строка\n".repeat(900),
            "// other\n".repeat(1100)
        );
        let mut scope = author::Scope::from([("billing.rs".into(), Some(body.clone()))]);
        let mut p = packet(&scope, "billing", "Fix calculateTax", "user text", true);
        assert!(p.original > p.body.len() * 3);
        assert!(p.body.contains("calculateTax") && p.body.contains("user text"));
        let json: Value = serde_json::from_str(p.body.lines().last().unwrap()).unwrap();
        assert_eq!(json["files"]["billing.rs"]["fragments"][1]["line"], 887);
        validate(&mut p.visible, "billing.rs", "42", "43").unwrap();
        validate(&mut p.visible, "billing.rs", "43", "44").unwrap();
        assert!(validate(&mut p.visible, "billing.rs", "never shown", "x").is_err());
        scope.insert("billing.rs".into(), Some(body + "// unseen"));
        assert_ne!(
            p.body,
            packet(&scope, "billing", "Fix calculateTax", "user text", true).body
        );
        assert!(packet(&scope, "billing", "unrelated", "", true)
            .visible
            .is_empty());
        assert_eq!(
            packet(&scope, "billing", "Fix calculateTax", "", false).body,
            author::prompt(&scope, "billing", "Fix calculateTax", "")
        );
    }
}
