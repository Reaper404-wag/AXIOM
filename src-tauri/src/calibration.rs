//! Project-local calibration for Auto. All samples come from visible evidence.
//! The existing ranker owns eligibility, reservations and execution.
use super::*;

const LIMIT: usize = 12;
const MIN: usize = 3;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Context {
    suite: String,
    files: String,
    family: String,
    task: String,
}
impl Context {
    pub(super) fn new(check: &str, files: &[String], task: &str) -> Option<Self> {
        if files.is_empty() || check == "git" || check.is_empty() {
            return None;
        }
        let names: BTreeSet<_> = files
            .iter()
            .map(|name| name.replace('\\', "/").to_lowercase())
            .collect();
        let types = names
            .iter()
            .map(|name| Path::new(name).extension()?.to_str())
            .collect::<Option<BTreeSet<_>>>();
        let files = editor::digest(json!(names).to_string());
        let family = types
            .map(|ext| editor::digest(json!(ext).to_string()))
            .unwrap_or_default();
        let task = editor::digest(format!(
            "{files}\n{}",
            task.split_whitespace().collect::<Vec<_>>().join(" ")
        ));
        Some(Self {
            suite: check.into(),
            files,
            family,
            task,
        })
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub(super) struct Signal {
    exact: bool,
    passed: i32,
    failed: i32,
    gaps: i32,
    recent_failures: bool,
    per_pass: Option<u64>,
    fit: i32,
    economy: i32,
}
impl Signal {
    fn count(&self) -> i32 {
        self.passed + self.failed + self.gaps
    }
}
struct Sample {
    context: Context,
    verdict: String,
    paid: Option<u64>,
}

#[derive(Default)]
pub(super) struct Trials(BTreeMap<(String, String, bool), Vec<Sample>>);
impl Trials {
    // Picks arrive newest first. Keep only the latest rated outcome of a
    // repeated task for each provider, even if a retry produced a new diff.
    pub(super) fn add(&mut self, p: &Pick) {
        let Some(context) = &p.context else { return };
        let group = self
            .0
            .entry((p.model.clone(), p.kind.clone(), p.repair))
            .or_default();
        group.push(Sample {
            context: context.clone(),
            verdict: p.verdict.clone(),
            paid: p.paid,
        });
    }
    fn signal(&self, ctx: &Context, kind: &str, repair: bool, c: &Candidate) -> Option<Signal> {
        let rows = self.0.get(&(c.model.clone(), kind.into(), repair))?;
        for exact in [true, false] {
            if !exact && ctx.family.is_empty() {
                break;
            }
            let mut seen = BTreeSet::new();
            let matches: Vec<_> = rows
                .iter()
                .filter(|s| {
                    let other = &s.context;
                    ctx.suite == other.suite
                        && (if exact {
                            ctx.files == other.files
                        } else {
                            ctx.family == other.family
                        })
                        && seen.insert(&other.task)
                })
                .take(LIMIT)
                .collect();
            if matches.len() < MIN {
                continue;
            }
            let mut s = Signal {
                exact,
                ..Default::default()
            };
            for m in &matches {
                match m.verdict.as_str() {
                    "passed" => s.passed += 1,
                    "failed" => s.failed += 1,
                    _ => s.gaps += 1,
                }
            }
            if s.passed >= MIN as i32 {
                let sum = matches
                    .iter()
                    .try_fold(0u64, |sum, m| sum.checked_add(m.paid.filter(|v| *v > 0)?));
                s.per_pass = sum.map(|v| v / s.passed as u64);
            }
            // Blend toward local results instead of awarding the same successes twice.
            let general = performance(c.passed, c.failed, c.gaps);
            let local = performance(s.passed, s.failed, s.gaps);
            let weight = if exact { 3 } else { 2 };
            s.fit = ((local - general) * weight / 4).clamp(-18, 18);
            s.recent_failures = matches.iter().take(2).all(|m| m.verdict == "failed");
            if s.recent_failures {
                s.fit = s.fit.min(0) - 12;
            }
            return Some(s);
        }
        None
    }
    pub(super) fn tune(
        &self,
        ctx: &Context,
        kind: &str,
        repair: bool,
        available: u64,
        options: &mut [Candidate],
    ) {
        for c in options.iter_mut() {
            if !c.cached && c.price <= available {
                c.signal = self.signal(ctx, kind, repair, c);
            }
        }
        // Only compare paid workers at the same specificity, with at least
        // three tested successes and complete receipts on both sides.
        for c in options.iter_mut() {
            if let Some(s) = &c.signal {
                c.score += s.fit;
            }
        }
        let leader = options
            .iter()
            .filter(|c| c.price <= available)
            .min_by(|a, b| super::order(a).cmp(&super::order(b)));
        let Some(reference) = leader.and_then(|c| c.signal.clone()) else {
            return;
        };
        let Some(cost) = reference.per_pass else {
            return;
        };
        for c in options {
            let Some(s) = &mut c.signal else { continue };
            let Some(price) = s.per_pass.filter(|_| !s.recent_failures) else {
                continue;
            };
            if s.exact != reference.exact
                || s.passed * reference.count() < reference.passed * s.count()
            {
                continue;
            }
            s.economy = if price <= cost / 2 {
                12
            } else if u128::from(price) * 5 <= u128::from(cost) * 4 {
                5
            } else {
                0
            };
            c.score += s.economy;
        }
    }
}

fn performance(passed: i32, failed: i32, gaps: i32) -> i32 {
    super::evidence(passed, failed) - 24 * gaps / (2 + gaps + passed)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn context(file: &str, task: usize) -> Context {
        Context::new("python", &[file.into()], &format!("update price {task}")).unwrap()
    }
    fn pick(model: &str, file: &str, n: usize, verdict: &str, paid: Option<u64>) -> Pick {
        Pick {
            wave: 0,
            kind: "code".into(),
            repair: false,
            model: model.into(),
            price: 50000,
            cached: false,
            available: 100000,
            options: vec![],
            before: String::new(),
            after: format!("{model}-{file}-{n}"),
            cache_key: None,
            verdict: verdict.into(),
            context: Some(context(file, n)),
            paid,
            baseline: None,
            stamp: None,
        }
    }
    fn candidate(model: &str, score: i32) -> Candidate {
        Candidate {
            model: model.into(),
            price: 50000,
            cached: false,
            passed: 3,
            failed: 0,
            score,
            gaps: 0,
            continuity: 0,
            signal: None,
            prediction: None,
        }
    }
    fn history() -> History {
        History {
            adjustments: Default::default(),
            counts: Default::default(),
            gaps: Default::default(),
            trials: Default::default(),
            book: Default::default(),
            seen: Default::default(),
            learn: true,
        }
    }
    #[test]
    fn distinct_tested_tasks_only_and_recent_window() {
        let mut h = history();
        for n in 0..20 {
            let mut p = pick("Claude", "price.js", n, "passed", Some(500));
            match n {
                0 => p.cached = true,
                1 => p.verdict = "unrated".into(),
                2 => p.verdict = "format".into(),
                3 => p.context = None,
                4 => p.repair = true,
                5 => p.kind = "docs".into(),
                6 => p.context.as_mut().unwrap().suite = "node".into(),
                7 => p.verdict = "unchanged".into(),
                _ => p.context = Some(context("price.js", 8 + n % 2)),
            }
            h.include(&[p.clone(), p]);
        }
        let c = candidate("Claude", 50);
        let ctx = context("price.js", 100);
        assert!(h.trials.signal(&ctx, "code", false, &c).is_none());
        for n in 20..40 {
            h.include(&[pick("Claude", "price.js", n, "passed", Some(500))]);
        }
        let s = h.trials.signal(&ctx, "code", false, &c).unwrap();
        assert_eq!(s.passed, 12);
        assert!(s.exact);
        assert!(
            !h.trials
                .signal(&context("rate.js", 0), "code", false, &c)
                .unwrap()
                .exact
        );
        assert!(h
            .trials
            .signal(&context("rate.rs", 0), "code", false, &c)
            .is_none());
        assert!(Context::new("git", &["price.js".into()], "task").is_none());
    }
    #[test]
    fn exact_files_beat_extension_and_a_good_step_ends_the_failure_streak() {
        let mut h = history();
        for n in 0..12 {
            h.include(&[pick("Claude", "other.js", n, "passed", Some(500))]);
        }
        for n in 0..4 {
            h.include(&[pick(
                "Claude",
                "price.js",
                n,
                if n < 2 { "failed" } else { "passed" },
                Some(500),
            )]);
        }
        let c = candidate("Claude", 50);
        let ctx = context("price.js", 0);
        let s = h.trials.signal(&ctx, "code", false, &c).unwrap();
        assert!(s.recent_failures && s.exact && s.fit <= -12);
        assert_eq!(s.count(), 4);
        let mut newer = history();
        newer.include(&[pick("Claude", "price.js", 5, "passed", Some(500))]);
        for n in 0..4 {
            newer.include(&[pick("Claude", "price.js", n, "failed", Some(500))]);
        }
        assert!(
            !newer
                .trials
                .signal(&ctx, "code", false, &c)
                .unwrap()
                .recent_failures
        );
    }
    #[test]
    fn actual_paid_cost_includes_failures_and_requires_no_loss_of_quality() {
        let evaluate = |a_failed: bool, b_failed: bool, receipt: Option<u64>| {
            let mut h = history();
            for n in 0..4 {
                for (model, failed, price) in [
                    ("Claude", a_failed, Some(3000)),
                    ("Gemini", b_failed, receipt),
                ] {
                    h.include(&[pick(
                        model,
                        "price.js",
                        n,
                        if n == 2 && failed { "failed" } else { "passed" },
                        price,
                    )]);
                }
            }
            let mut options = [candidate("Claude", 50), candidate("Gemini", 40)];
            h.trials
                .tune(&context("price.js", 6), "code", false, 60000, &mut options);
            options[1].signal.clone().unwrap()
        };
        let s = evaluate(true, true, Some(1200));
        assert_eq!(s.per_pass, Some(1600));
        assert_eq!(s.economy, 12);
        assert_eq!(evaluate(false, true, Some(1200)).economy, 0);
        assert_eq!(evaluate(false, false, None).economy, 0);
        assert_eq!(evaluate(false, false, Some(2400)).economy, 5);
        assert_eq!(evaluate(false, false, Some(2401)).economy, 0);
    }
    #[test]
    fn current_mission_precedes_previous_attempts_and_old_picks_still_load() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("repo");
        fs::create_dir(&dir).unwrap();
        ws::init(&dir, true).unwrap();
        let e = Engine::open(d.path().join("db")).unwrap();
        let project = e.register(&dir).unwrap();
        let picks: Vec<_> = (0..4)
            .map(|n| pick("Claude", "price.js", n, "failed", Some(500)))
            .collect();
        let mut legacy = json!(&picks[0]);
        for key in ["paid", "baseline", "context"] {
            legacy.as_object_mut().unwrap().remove(key);
        }
        let old: Pick = serde_json::from_value(legacy).unwrap();
        assert!(old.context.is_none() && old.paid.is_none());
        let j = Job {
            id: "previous".into(),
            mode: "mission".into(),
            project: project.clone(),
            stage: "paused".into(),
            diff: "previous".into(),
            metadata: json!({"spec":{"check":"python","road":{"team":{}}},"check_failed":true,"picks":picks}),
            ..Default::default()
        };
        e.save(&j, true).unwrap();
        let mut success = pick("Claude", "price.js", 3, "passed", Some(800));
        success.after = "verified".into();
        let h = History::with_current(&e, &project, &[success]).unwrap();
        let s = h
            .trials
            .signal(
                &context("price.js", 0),
                "code",
                false,
                &candidate("Claude", 50),
            )
            .unwrap();
        assert_eq!((s.count(), s.passed, s.recent_failures), (4, 1, false));
    }
    #[test]
    fn cached_and_unaffordable_options_are_never_boosted() {
        let mut h = history();
        for n in 0..4 {
            h.include(&[pick("Claude", "price.js", n, "passed", Some(50))]);
        }
        let mut options = [candidate("Claude", 50), candidate("Claude", 50)];
        options[0].cached = true;
        options[0].price = 0;
        h.trials
            .tune(&context("price.js", 6), "code", false, 1, &mut options);
        assert!(options.iter().all(|c| c.signal.is_none()));
    }
    #[test]
    fn auto_switches_on_receipts_after_restart_respects_memory_and_scope() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("repo");
        fs::create_dir(&dir).unwrap();
        ws::init(&dir, true).unwrap();
        let e = Engine::open(d.path().join("db")).unwrap();
        let project = e.register(&dir).unwrap();
        let team = Team {
            models: vec!["DeepSeek".into(), "Gemini".into()],
            quality: "auto".into(),
            cap: 500000,
            repair: false,
        };
        for n in 0..3 {
            let picks = [
                pick("DeepSeek", "price.js", n, "passed", Some(3000)),
                pick("Gemini", "price.js", n, "passed", Some(1000)),
            ];
            let j = Job {
                id: format!("test-{n}"),
                mode: "mission".into(),
                project: project.clone(),
                stage: "ready".into(),
                diff: format!("diff-{n}"),
                metadata: json!({"spec":{"check":"python","road":{"team":team}},"approved":true,"picks":picks}),
                ..Default::default()
            };
            e.save(&j, true).unwrap();
        }
        drop(e);
        let e = Engine::open(d.path().join("db")).unwrap();
        let keys = Keys::from([
            ("Gemini".into(), "offline".into()),
            ("DeepSeek".into(), "offline".into()),
        ]);
        let rank = |team: &Team| {
            let h = History::load(&e, &project).unwrap();
            Round {
                project: &project,
                dir: &dir,
                check: "python",
                goal: "discount",
                team,
                files: &["price.js".into()],
                available: team.cap,
                keys: &keys,
                history: &h,
                previous: None,
                repair_from: None,
                allow_cache: true,
                remaining: 1,
            }
            .rank(&e, 0, "Update price.js")
            .unwrap()
        };
        let p = rank(&team);
        assert_eq!(p.baseline.as_deref(), Some("DeepSeek"));
        assert_eq!(p.model, "Gemini");
        let mut fixed = team.clone();
        fixed.quality = "balanced".into();
        assert_eq!(rank(&fixed).model, "DeepSeek");
        let mut restricted = team.clone();
        restricted.models = vec!["DeepSeek".into()];
        assert_eq!(rank(&restricted).model, "DeepSeek");
        e.db.lock()
            .unwrap()
            .execute("INSERT INTO learning VALUES (?,0)", [&project])
            .unwrap();
        let off = rank(&team);
        assert!(off.context.is_none() && off.baseline.is_none());
        assert_eq!(off.model, "DeepSeek");
        e.db.lock()
            .unwrap()
            .execute("UPDATE learning SET enabled=1", [])
            .unwrap();
        e.db.lock()
            .unwrap()
            .execute("UPDATE evidence SET hidden=1 WHERE job='test-1'", [])
            .unwrap();
        assert_eq!(rank(&team).model, "DeepSeek");
        assert!(rank(&team).baseline.is_none());
    }
}
