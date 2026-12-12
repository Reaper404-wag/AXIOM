//! Runtime changes may only split approved pairs. Task IDs, file scopes,
// worker order and prior results are immutable. Never add new work.
use super::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Split {
    at: usize,
    wave: usize,
    first: usize,
    second: usize,
    reason: String,
    via: String,
    discarded: String,
}

fn divide<T>(rows: &mut Vec<Vec<T>>, wave: usize) -> Res<()> {
    let pair = rows
        .get_mut(wave)
        .filter(|r| r.len() == 2)
        .ok_or("Expected a pair")?;
    let right = pair.split_off(1);
    rows.insert(wave + 1, right);
    Ok(())
}

fn apply(plan: &mut router::Plan, event: &Split) -> Res<()> {
    let g = plan.graph.as_mut().ok_or("Missing graph")?;
    if g.order.get(event.wave) != Some(&vec![event.first, event.second]) || event.wave < event.at {
        return Err("Invalid schedule history".into());
    }
    g.separate(event.wave, &event.reason, &event.via)?;
    divide(&mut plan.groups, event.wave)
}

impl Board {
    pub(super) fn route(&self) -> Option<&router::Plan> {
        self.adjusted.as_ref().or(self.spec.route.as_ref())
    }

    pub(super) fn rebuild_schedule(&mut self, events: Vec<Split>) -> Res<()> {
        if events.is_empty() {
            return Ok(());
        }
        if !self.spec.replan || events.len() > 30 {
            return Err("Invalid replan".into());
        }
        let mut plan = self.spec.route.clone().ok_or("Missing plan")?;
        for event in &events {
            apply(&mut plan, event)?;
        }
        if plan
            .groups
            .iter()
            .map(Vec::len)
            .ne(self.waves.iter().map(Vec::len))
        {
            return Err("Invalid saved stages".into());
        }
        self.adjusted = Some(plan);
        self.splits = events;
        Ok(())
    }

    fn separate(&mut self, wave: usize, reason: &str, via: &str, discarded: &str) -> Res<()> {
        if !self.spec.replan || wave < self.cursor {
            return Err("Replanning disabled".into());
        }
        let mut plan = self.route().cloned().ok_or("Missing plan")?;
        let ids = plan
            .graph
            .as_ref()
            .and_then(|g| g.order.get(wave))
            .filter(|ids| ids.len() == 2)
            .ok_or("Missing pair")?;
        let event = Split {
            at: self.cursor,
            wave,
            first: ids[0],
            second: ids[1],
            reason: reason.into(),
            via: via.into(),
            discarded: discarded.into(),
        };
        apply(&mut plan, &event)?;
        divide(&mut self.waves, wave)?;
        if !self.live.is_empty() {
            divide(&mut self.live, wave)?;
        }
        // Old projections refer to the unsplit pair. Re-price before the next request.
        self.projected.clear();
        for update in &mut self.switches {
            if update.wave > wave {
                update.wave += 1;
            } else if update.wave == wave && update.slot == 1 {
                update.wave += 1;
                update.slot = 0;
            }
        }
        self.log(format!(
            "↳ #{} → #{} · {reason} · {via}",
            event.first, event.second
        ));
        self.adjusted = Some(plan);
        self.splits.push(event);
        Ok(())
    }

    // After repairing a failing check, isolate the next pair to make
    // regressions attributable to a single step. Later pairs stay intact.
    pub(super) fn after_repair(&mut self, path: &str) -> Res<()> {
        if self.spec.replan {
            if let Some(i) = (self.cursor..self.waves.len()).find(|&i| self.waves[i].len() == 2) {
                self.separate(i, "repair", path, "")?;
            }
        }
        Ok(())
    }

    pub(super) fn reconcile(&mut self, j: &Job, results: &mut Vec<Job>, path: &str) -> Res<()> {
        if !self.spec.replan || results.len() != 2 || self.replays >= 2 {
            return Err(format!("Конфликт файлов / Overlapping edits · {path}"));
        }
        self.separate(self.cursor, "collision", path, &results[1].id)?;
        // Both replies have already been billed. Only the first patch can be
        // merged; the other step must see the verified state on its next run.
        self.replays += 1;
        self.local_replays += 1;
        results.truncate(1);
        self.pending.truncate(1);
        self.pending_key = wave_key(j, self, &self.waves[self.cursor]);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn project(tmp: &tempfile::TempDir) -> (Engine, Spec) {
        let e = Engine::open(tmp.path().join("db")).unwrap();
        let dir = tmp.path().join("sample");
        fs::create_dir(&dir).unwrap();
        ws::init(&dir, true).unwrap();
        fs::write(dir.join("notes.md"), "notes\n").unwrap();
        ws::git(&dir, &["add", "notes.md"]).unwrap();
        ws::git(
            &dir,
            &[
                "-c",
                "user.name=AXIOM",
                "-c",
                "user.email=local@axiom.invalid",
                "commit",
                "--no-gpg-sign",
                "-m",
                "fixture",
            ],
        )
        .unwrap();
        let spec = Spec {
            steps: "Fix price.js\nUpdate notes.md\n[1, 2] Finish price.js".into(),
            task: "goal".into(),
            project: e.register(&dir).unwrap(),
            graph: true,
            parallel: true,
            ..Default::default()
        };
        (e, spec)
    }
    #[tokio::test]
    async fn concurrent_workers_touch_the_same_file_and_second_rebases_after_gate() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut s) = project(&tmp);
        s.steps = "Overlap fixture A price.js\nOverlap fixture B notes.md".into();
        s.replan = true;
        s.check = "git".into();
        s.reserve = 20;
        s.minutes = 1;
        s.id = "10000000-0000-0000-0000-000000000033".into();
        let plan = router::propose(&e, &s, &["Codex".into()], "").unwrap();
        assert_eq!(plan.groups[0].len(), 2);
        s.route = Some(plan);
        let id = begin(&e, s, Keys::new()).await.unwrap();
        let j = e.get(&id).unwrap();
        assert_eq!(j.stage, "ready", "{}", j.error);
        assert!(
            j.diff.contains("+first\n+second on verified first"),
            "{}",
            j.diff
        );
        assert!(!j.diff.contains("discard me"));
        assert_eq!(j.metadata["agents"].as_array().unwrap().len(), 3);
        assert_eq!(j.metadata["verified"], 2);
        assert_eq!(j.metadata["splits"][0]["via"], "shared.txt");
        assert_eq!(j.metadata["gates"].as_array().unwrap().len(), 2);
        assert_eq!(continuation::totals(&e, &id).unwrap().replays, 1);
        assert_eq!(j.cost, 0);
        assert_eq!(ws::clean(Path::new(&j.project)).unwrap(), j.base);
    }
    #[test]
    fn collision_preserves_accepted_work_and_rebuilds_after_restart() {
        let tmp = tempfile::tempdir().unwrap();
        let (e, mut spec) = project(&tmp);
        let plan = router::propose(&e, &spec, &["Codex".into()], "").unwrap();
        assert_eq!(plan.groups[0].len(), 2);
        spec.route = Some(plan.clone());
        let mut b = Board {
            waves: plan.waves(),
            spec,
            pending: vec!["a".into(), "b".into()],
            live: vec![vec!["first".into(), "second".into()], vec!["third".into()]],
            ..Default::default()
        };
        let parent = Job::default();
        let mut results = vec![
            Job {
                id: "a".into(),
                ..Default::default()
            },
            Job {
                id: "b".into(),
                ..Default::default()
            },
        ];
        assert!(b.reconcile(&parent, &mut results, "collision.rs").is_err());
        b.spec.replan = true;
        b.replays = 2;
        assert!(b.reconcile(&parent, &mut results, "collision.rs").is_err());
        b.replays = 0;
        b.reconcile(&parent, &mut results, "collision.rs").unwrap();
        assert_eq!(b.replays, 1);
        assert_eq!(results.len(), 1);
        assert_eq!(b.pending, vec!["a"]);
        assert_eq!(b.live[1], vec!["second"]);
        assert_eq!(b.waves.len(), 3);
        assert_eq!(b.spec.route.as_ref(), Some(&plan));
        let saved: Board = serde_json::from_value(json!(b)).unwrap();
        let mut resumed = Board {
            spec: saved.spec,
            waves: saved.waves,
            ..Default::default()
        };
        resumed.rebuild_schedule(saved.splits).unwrap();
        assert_eq!(resumed.route(), b.route());
        assert!(resumed
            .route()
            .unwrap()
            .graph
            .as_ref()
            .unwrap()
            .needs_check(1, 0));
        assert_eq!(resumed.route().unwrap().waves(), resumed.waves);
    }
}
