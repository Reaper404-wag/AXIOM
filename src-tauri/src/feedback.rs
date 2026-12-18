//! Feedback from real Auto decisions, reconstructed from visible evidence.
//! The authorization price is never replaced by a statistical estimate.
use super::*;

const LIMIT: usize = 12;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Prediction {
    pub success: i32,
    pub expected: u64,
    pub samples: usize,
    pub receipts: usize,
    pub points: i32,
}
#[derive(Clone)]
struct Trial {
    key: String,
    predicted: i32,
    passed: bool,
    expected: u64,
    paid: Option<u64>,
    cap: u64,
    profile_count: usize,
}
type Group = (String, String, String, bool);
#[derive(Default)]
pub(super) struct Book(BTreeMap<Group, Vec<Trial>>);

impl Pick {
    fn prediction(&self) -> Option<&Prediction> {
        self.options
            .iter()
            .find(|c| c.model == self.model)?
            .prediction
            .as_ref()
    }
    pub(crate) fn expected_cost(&self) -> u64 {
        if self.cached {
            0
        } else {
            self.prediction()
                .map_or(self.price, |p| p.expected.min(self.price))
        }
    }
}

impl Book {
    // Newest result of a task wins. Replaying a checkpoint cannot create
    // extra successes. A manual override is not a test result.
    pub(super) fn observe(&mut self, p: &Pick) {
        let (Some(stamp), Some(f)) = (&p.stamp, p.prediction()) else {
            return;
        };
        if p.cached
            || p.after.is_empty()
            || !matches!(p.verdict.as_str(), "passed" | "failed" | "gap" | "control")
        {
            return;
        }
        let key = (p.model.clone(), p.kind.clone(), stamp.0.clone(), p.repair);
        let rows = self.0.entry(key).or_default();
        if rows.len() >= LIMIT || rows.iter().any(|r| r.key == stamp.1) {
            return;
        }
        rows.push(Trial {
            key: stamp.1.clone(),
            passed: p.verdict == "passed",
            predicted: f.success.clamp(0, 100),
            expected: f.expected,
            paid: p.paid.filter(|&v| v > 0 && p.price > 0),
            cap: p.price,
            profile_count: p.options.len(),
        });
    }
    pub(super) fn predict(
        &self,
        c: &Candidate,
        kind: &str,
        suite: &str,
        repair: bool,
    ) -> Prediction {
        let rows = self
            .0
            .get(&(c.model.clone(), kind.into(), suite.into(), repair))
            .map_or(&[][..], Vec::as_slice);
        forecast(rows, c.price)
    }
    pub(super) fn report(&self) -> Value {
        let mut groups = Vec::new();
        for ((model, kind, suite, repair), rows) in &self.0 {
            let next = forecast(rows, 0);
            let n = rows.len() as i64;
            let mut quoted = 0u64;
            let mut spent = 0u64;
            let mut absolute = 0u64;
            let mut success = 0;
            let mut predicted = 0;
            let mut solo = [0, 0];
            let mut team = [0, 0];
            for r in rows {
                let outcome = i64::from(r.passed);
                success += outcome;
                predicted += i64::from(r.predicted);
                let bucket = if r.profile_count == 1 {
                    &mut solo
                } else {
                    &mut team
                };
                bucket[0] += outcome;
                bucket[1] += 1;
                if let Some(cost) = r.paid {
                    quoted = quoted.saturating_add(r.expected);
                    spent = spent.saturating_add(cost);
                    absolute = absolute.saturating_add(r.expected.abs_diff(cost));
                }
            }
            groups.push(json!({"model":model,"kind":kind,"suite":suite,"repair":repair,
                "count":n,"passed":success,"predicted":predicted/n,"next":next.success,"points":next.points,
                "receipts":next.receipts,"expected":quoted,"actual":spent,"mae":absolute.checked_div(next.receipts as u64),
                "solo":solo,"team":team}));
        }
        json!(groups)
    }
}

fn forecast(rows: &[Trial], cap: u64) -> Prediction {
    let n = rows.len() as i32;
    let passed = rows.iter().filter(|r| r.passed).count() as i32;
    let mut ratios = vec![];
    let mut misses = 0;
    for r in rows {
        if let Some(paid) = r.paid {
            ratios.push((paid.saturating_mul(1000) / r.cap).clamp(1, 1000));
            if paid > r.expected.saturating_mul(5) / 4 {
                misses += 1
            }
        }
    }
    ratios.sort_unstable();
    // A cold estimate is explicit. Never infer a zero price from a missing receipt.
    let fraction = if ratios.len() < 3 {
        500
    } else {
        ratios[(3 * ratios.len() - 1) / 4]
    };
    let expected = cap.saturating_mul(fraction).div_ceil(1000).min(cap);
    let mut points = 0;
    let mut success = 50;
    if n >= 3 {
        let residual = (100 * passed - rows.iter().map(|r| r.predicted).sum::<i32>()) / (n + 3);
        // Existing routing already scores quality. Correct only its calibration
        // error, with shrinkage and a hard limit on the influence of this term.
        success = ((passed + 1) * 100 / (n + 2) + residual / 4).clamp(5, 95);
        points = (residual / 4).clamp(-8, 5);
        if passed * 2 <= n || rows.iter().take(2).all(|r| !r.passed) {
            points = points.min(0)
        }
        if ratios.len() >= 3 && misses * 2 > ratios.len() {
            points -= 3
        }
    }
    Prediction {
        samples: rows.len(),
        success,
        expected,
        receipts: ratios.len(),
        points,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_feedback_uses_relative_charges_and_keeps_cold_prior() {
        let mut rows = vec![
            Trial {
                key: String::new(),
                predicted: 50,
                passed: true,
                expected: 500,
                cap: 1000,
                paid: Some(200),
                profile_count: 2
            };
            3
        ];
        let cold = forecast(&rows[..2], 2000);
        assert_eq!((cold.expected, cold.points, cold.success), (1000, 0, 50));
        let good = forecast(&rows, 2000);
        assert_eq!((good.expected, good.points), (400, 5));
        assert!(good.success > 50);
        for r in &mut rows {
            r.paid = Some(900);
            r.passed = false;
            r.predicted = 95;
        }
        let bad = forecast(&rows, 2000);
        assert_eq!((bad.expected, bad.points), (1800, -11));
        assert!(bad.success < 50);
        rows[0].paid = None;
        assert_eq!(forecast(&rows, 2000).expected, 1000);
    }
    #[test]
    fn history_replays_distinct_verified_tasks_and_honors_forgetting() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("repo");
        fs::create_dir(&root).unwrap();
        ws::init(&root, true).unwrap();
        let e = Engine::open(d.path().join("db")).unwrap();
        let project = e.register(&root).unwrap();
        let team = Team {
            models: vec!["Codex".into()],
            quality: "auto".into(),
            cap: 0,
            repair: false,
        };
        let choose = |engine: &Engine, task: &str| {
            Round {
                check: "python",
                project: &project,
                dir: &root,
                goal: "private fixture",
                team: &team,
                files: &[],
                available: 0,
                keys: &Keys::new(),
                history: &History::load(engine, &project).unwrap(),
                previous: None,
                repair_from: None,
                allow_cache: false,
                remaining: 1,
            }
            .rank(engine, 0, task)
            .unwrap()
        };
        for n in 0..7 {
            let task = format!("Implement private fixture {}", if n == 3 { 2 } else { n });
            let mut p = choose(&e, &task);
            p.after = format!("diff-{n}");
            p.cached = n == 4;
            p.verdict = "passed".into();
            let j = Job {
                id: format!("test-{n}"),
                mode: "mission".into(),
                stage: "ready".into(),
                project: project.clone(),
                task,
                diff: format!("diff-{n}"),
                held: if n == 5 { 1 } else { 0 },
                metadata: json!({"spec":{"check":"python","road":{"team":{"quality":"auto"}}},"approved":true,
                "accept":{"manual":if n==6{"Manual"}else{""}},"picks":[p]}),
                ..Default::default()
            };
            e.save(&j, true).unwrap();
        }
        drop(e);
        let e = Engine::open(d.path().join("db")).unwrap();
        let report = History::load(&e, &project).unwrap().report();
        assert_eq!(report[0]["count"], 3, "{report}");
        assert_eq!(report[0]["solo"], json!([3, 3]));
        assert!(!report.to_string().contains("private"));
        assert!(choose(&e, "Implement feature").prediction().unwrap().points > 0);
        e.db.lock()
            .unwrap()
            .execute("UPDATE evidence SET hidden=1 WHERE job='test-0'", [])
            .unwrap();
        assert_eq!(
            choose(&e, "Implement feature").prediction().unwrap().points,
            0
        );
        e.db.lock()
            .unwrap()
            .execute("INSERT OR REPLACE INTO learning VALUES (?,0)", [&project])
            .unwrap();
        assert!(choose(&e, "Implement feature").prediction().is_none());
    }
}
