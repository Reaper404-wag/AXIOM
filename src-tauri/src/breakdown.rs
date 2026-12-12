//! Build editable, offline task drafts from milestone briefs. No worker calls here.
use super::*;

pub const INSTRUCTIONS: &str = r#"Read-only project decomposition. Do not edit files or run the implementation.
Inspect the actual repository, constraints and tests. Identify module boundaries, shared contracts and migration risks. For a large project group work into deliverable milestones, each a usable vertical slice. Keep small requests small. Cover integration, regression tests and necessary documentation. Use the user's language.
Start with a short explanation of assumptions and risks. Then output 1 to 60 tasks, one line per task, in this grammar:
STEP: milestone / deliverable, exact repository-relative path(s), observable acceptance check
STEP: [1] next milestone / deliverable, path(s), check
STEP: [1, 2] integration deliverable, path(s), check
Use only STEP: lines in the task list. No bullet or explicit task number. IDs are the 1-based positions of those lines. Brackets mean prerequisites, using only earlier IDs. Omit brackets for independent tasks. Include all real dependency edges but do not serialize unrelated work. Prefer a single owner per changed file. Never assign changes to protected paths. Each step must be executable on its own with the overall goal and the files at that point. Each step under 500 characters. Never claim planned checks ran."#;

fn strip_marker(line: &str) -> &str {
    let line = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .or_else(|| line.strip_prefix("• "))
        .unwrap_or(line)
        .trim();
    let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
    if rest.len() != line.len() {
        if let Some(task) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return task.trim();
        }
    }
    line
}

fn milestones(goal: &str) -> Res<Vec<(String, Vec<String>)>> {
    if goal.trim().is_empty() || goal.len() > 16000 {
        return Err("Проверьте цель / Invalid brief".into());
    }
    let mut groups = vec![];
    let mut label = String::new();
    let mut lines = vec![];
    for line in goal.lines().map(str::trim).filter(|s| !s.is_empty()) {
        if line.starts_with('#') && line.trim_start_matches('#').starts_with(' ') {
            if !lines.is_empty() {
                groups.push((label, std::mem::take(&mut lines)));
            }
            label = line.trim_start_matches('#').trim().to_owned();
            continue;
        }
        let line = strip_marker(line);
        if line.starts_with("[x] ") || line.starts_with("[X] ") {
            continue;
        }
        let text = line.strip_prefix("[ ] ").unwrap_or(line).trim();
        if text.starts_with('[') || text.starts_with('+') {
            return Err("Для готовых зависимостей используйте поле шагов / Paste existing dependencies into Steps".into());
        }
        if !text.is_empty() {
            lines.push(text.to_string())
        }
    }
    if !lines.is_empty() {
        groups.push((label, lines))
    }
    let n: usize = groups.iter().map(|(_, tasks)| tasks.len()).sum();
    if !(1..=60).contains(&n) {
        return Err("1–60 требований / Use 1 to 60 requirements".into());
    }
    Ok(groups)
}

fn draft(goal: &str, mut tests: impl FnMut(&str) -> Res<Vec<String>>) -> Res<String> {
    let groups = milestones(goal)?;
    let mut result = vec![];
    let mut prev = Vec::<String>::new();
    let english = !goal
        .chars()
        .any(|c| ('А'..='я').contains(&c) || c == 'ё' || c == 'Ё');
    for (label, tasks) in groups {
        let start = result.len() + 1;
        let prefix = if prev.is_empty() {
            String::new()
        } else {
            format!("[{}] ", prev.join(", "))
        };
        let mut suites = std::collections::BTreeMap::<String, Vec<usize>>::new();
        for task in tasks {
            let id = result.len() + 1;
            for file in tests(&task)? {
                if !goal.to_lowercase().contains(&file.to_lowercase()) {
                    suites.entry(file).or_default().push(id);
                }
            }
            let title = if label.is_empty() {
                task
            } else {
                format!("{label} · {task}")
            };
            result.push(format!("{prefix}{title}"));
        }
        let end = result.len();
        let mut leaves: std::collections::BTreeSet<_> = (start..=end).collect();
        for (file, ids) in suites {
            let refs = ids
                .iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            for id in ids {
                leaves.remove(&id);
            }
            let step = if english {
                format!("Add regression coverage in {file} for steps {refs}. Verify expected behavior and boundary cases.")
            } else {
                format!("В {file} добавь регрессионные тесты для шагов {refs}. Проверь ожидаемый результат и граничные случаи.")
            };
            result.push(format!("[{refs}] {step}"));
            leaves.insert(result.len());
        }
        prev = leaves.into_iter().map(|id| id.to_string()).collect();
    }
    let text = result.join("\n");
    if result.len() > 60 || text.len() > 48000 || result.iter().any(|s| s.len() > 8000) {
        return Err(
            "План превышает лимит. Отключите тестовые шаги или разделите цель / Plan too large"
                .into(),
        );
    }
    graph::parse(&result)?;
    Ok(text)
}
pub fn build(e: &Engine, path: &str, goal: &str, tests: bool) -> Res<String> {
    let (_lease, _rx) = e.acquire("breakdown")?;
    e.memory(path)?;
    if !tests {
        return draft(goal, |_| Ok(vec![]));
    }
    context::refresh(e, path)?;
    let map = code_map::Map::build(e, path)?;
    let rules = decisions::rules(e, path)?;
    draft(goal, |task| {
        if code_map::intent(task) != "code" {
            return Ok(vec![]);
        }
        let names = router::target(&map.rank(e, path, task)?);
        if names.is_empty() || !router::explicit_paths_resolved(task, &names) {
            return Ok(vec![]);
        }
        let mut files = map.test_files(&names);
        files.retain(|n| decisions::allow(&rules, n).is_ok());
        Ok(files)
    })
}
#[tauri::command]
pub async fn decompose(
    state: State<'_, Engine>,
    path: String,
    goal: String,
    tests: bool,
) -> Res<String> {
    build(&state, &path, &goal, tests)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn joins_milestones_after_all_implementation_and_test_steps() {
        let goal =
            "## API\n1. Update price\n- [ ] Update tax\n* [x] done\n- independent\n## UI\n• Render";
        let d = draft(goal, |s| {
            Ok(if s.contains("Update") {
                vec!["tests/price.ts".into()]
            } else {
                vec![]
            })
        })
        .unwrap();
        let v: Vec<_> = d.lines().collect();
        assert_eq!(v.len(), 5);
        assert!(v[3].starts_with("[1, 2] "));
        assert_eq!(v[4], "[3, 4] UI · Render");
    }
    #[test]
    fn rejects_overflow_and_does_not_duplicate_explicit_tests() {
        assert!(draft(&"task\n".repeat(61), |_| Ok(vec![])).is_err());
        assert!(draft("[2] task", |_| Ok(vec![])).is_err());
        let d = draft("fix\nedit test_a.py", |_| Ok(vec!["test_a.py".into()])).unwrap();
        assert_eq!(d, "fix\nedit test_a.py");
    }
}
