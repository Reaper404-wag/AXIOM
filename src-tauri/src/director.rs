//! Local, deterministic assignments. Money is in millionths of a dollar.
//! The caller approves the provider pool and file list before the first turn.
use super::*;
use std::collections::BTreeMap;
#[path = "calibration.rs"]
mod calibration;
#[path = "feedback.rs"]
mod feedback;
use calibration::{Context as TaskContext, Signal, Trials};

fn evidence(passed: i32, failed: i32) -> i32 {
    (36 * (passed - 2 * failed) / (3 + passed + 2 * failed)).clamp(-30, 25)
}
fn order(c: &Candidate) -> (std::cmp::Reverse<i32>, u64, &str) {
    (std::cmp::Reverse(c.score), c.price, c.model.as_str())
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub struct Team {
    pub models: Vec<String>,
    pub quality: String,
    pub cap: u64,
    pub repair: bool,
}
impl Team {
    pub fn validate(&self) -> Res<()> {
        let mut names = BTreeSet::new();
        if self.models.is_empty()
            || self.cap > 1_000_000_000
            || !matches!(
                self.quality.as_str(),
                "auto" | "economy" | "balanced" | "quality"
            )
            || self.models.iter().any(|m| {
                !names.insert(m)
                    || !matches!(
                        m.as_str(),
                        "Codex" | "Claude" | "Gemini" | "DeepSeek" | "Ollama"
                    )
            })
        {
            return Err("Проверьте состав команды и лимит / Invalid team policy".into());
        }
        Ok(())
    }
    pub fn check_keys(&self, keys: &Keys) -> Res<()> {
        for name in &self.models {
            if name != "Codex" && keys.get(name).is_none_or(|k| k.trim().is_empty()) {
                return Err(format!("Подключите модель / Connect · {name}"));
            }
        }
        Ok(())
    }
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Candidate {
    model: String,
    price: u64,
    cached: bool,
    passed: i32,
    failed: i32,
    score: i32,
    #[serde(default)]
    gaps: i32,
    #[serde(default)]
    continuity: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    signal: Option<Signal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prediction: Option<feedback::Prediction>,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Pick {
    wave: usize,
    kind: String,
    repair: bool,
    pub model: String,
    pub price: u64,
    pub cached: bool,
    available: u64,
    options: Vec<Candidate>,
    before: String,
    after: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) cache_key: Option<String>,
    verdict: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    context: Option<TaskContext>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    paid: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    baseline: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stamp: Option<(String, String)>,
}
impl Pick {
    pub(super) fn receipt(&mut self, w: &Job, provider: &str, wave: usize) {
        if self.model != provider || self.wave != wave || self.verdict != "pending" {
            return;
        }
        self.cached = w.metadata["cacheHit"].as_bool().unwrap_or(false);
        self.paid = w.payout["cost"]
            .as_u64()
            .filter(|cost| *cost > 0 && !self.cached);
    }
}
type Scores = BTreeMap<(String, String), (i32, i32)>;
pub struct History {
    pub adjustments: BTreeMap<String, i32>,
    counts: Scores,
    trials: Trials,
    book: feedback::Book,
    gaps: BTreeMap<(String, String), i32>,
    seen: BTreeSet<(String, String, String)>,
    learn: bool,
}
impl History {
    pub fn load(e: &Engine, path: &str) -> Res<Self> {
        Self::with_current(e, path, &[])
    }
    pub(crate) fn report(&self) -> Value {
        self.book.report()
    }
    fn with_current(e: &Engine, path: &str, picks: &[Pick]) -> Res<Self> {
        let mut history = Self {
            adjustments: Default::default(),
            counts: memory::outcomes(e, path)?,
            trials: Trials::default(),
            book: Default::default(),
            gaps: BTreeMap::new(),
            seen: BTreeSet::new(),
            learn: false,
        };
        let db = e.db.lock().unwrap();
        if !memory::enabled(&db, path)? {
            return Ok(history);
        }
        history.learn = true;
        // The current mission has fresher results than the latest saved checkpoint.
        history.include_valid(picks, true);
        // Only visible project evidence. A restored job can contain earlier
        // decisions, so deduplicate by patch, model and intent.
        let mut q=db.prepare("SELECT coalesce(json_extract(j.data,'$.metadata.picks'),'[]'),coalesce(json_extract(j.data,'$.metadata.accept.manual'),'')='',coalesce(json_extract(j.data,'$.held'),0)=0 FROM evidence v JOIN jobs j ON v.job=j.id
        WHERE v.project=? AND v.hidden=0 AND json_extract(v.details,'$.directed')=1
        ORDER BY v.updated DESC, v.job DESC LIMIT 100").map_err(err)?;
        let rows = q
            .query_map([path], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, bool>(1)? && r.get::<_, bool>(2)?,
                ))
            })
            .map_err(err)?;
        for row in rows {
            let (raw, reliable) = row.map_err(err)?;
            let picks: Vec<Pick> = serde_json::from_str(&raw).map_err(err)?;
            history.include_valid(&picks, reliable);
        }
        Ok(history)
    }
    #[cfg(test)]
    fn include(&mut self, picks: &[Pick]) {
        self.include_valid(picks, true)
    }
    fn include_valid(&mut self, picks: &[Pick], reliable: bool) {
        if !self.learn || !reliable {
            return;
        }
        for p in picks.iter().rev() {
            if p.cached
                || !matches!(p.verdict.as_str(), "passed" | "failed" | "gap" | "control")
                || p.after.is_empty()
                || !self
                    .seen
                    .insert((p.after.clone(), p.model.clone(), p.kind.clone()))
            {
                continue;
            }
            self.trials.add(p);
            self.book.observe(p);
            if matches!(p.verdict.as_str(), "gap" | "control") {
                *self
                    .gaps
                    .entry((p.model.clone(), p.kind.clone()))
                    .or_default() += 1;
                continue;
            }
            let entry = self
                .counts
                .entry((p.model.clone(), p.kind.clone()))
                .or_default();
            if p.verdict == "passed" {
                entry.0 += 1
            } else {
                entry.1 += 1
            }
        }
    }
}
pub struct Round<'a> {
    pub project: &'a str,
    pub dir: &'a Path,
    pub goal: &'a str,
    pub team: &'a Team,
    pub check: &'a str,
    pub files: &'a [String],
    pub available: u64,
    pub keys: &'a Keys,
    pub history: &'a History,
    pub previous: Option<(&'a str, bool)>,
    pub repair_from: Option<&'a str>,
    pub allow_cache: bool,
    pub remaining: usize,
}
impl Round<'_> {
    pub fn rank(&self, e: &Engine, wave: usize, task: &str) -> Res<Pick> {
        let kind = code_map::intent(task);
        let mut options = vec![];
        let body = if !self.files.is_empty() && self.team.models.iter().any(|m| m != "Codex") {
            let scope = author::load(self.dir, self.files)?;
            author::check_tracking(self.dir, &scope)?;
            let rules = decisions::rules(e, self.project)?;
            for name in self.files {
                decisions::allow(&rules, name)?
            }
            Some(compact::packet(&scope, self.goal, task, "", true).body)
        } else {
            None
        };
        for model in &self.team.models {
            let (price, cached) = if model == "Codex" {
                // A failed scoped edit never grants a replacement full access.
                if self.repair_from.is_some_and(|m| m != "Codex") {
                    continue;
                }
                (0, false)
            } else {
                let Some(body) = &body else { continue };
                let key = self.keys.get(model).ok_or("Missing model key")?;
                let ticket =
                    advisors::Ticket::prepare(e, self.project, model, key, body, self.allow_cache)?;
                (ticket.price, ticket.hit())
            };
            let (passed, failed) = self
                .history
                .counts
                .get(&(model.clone(), kind.into()))
                .copied()
                .unwrap_or_default();
            // Shrink tiny samples toward the role preference. Bound history's
            // influence even after hundreds of successful jobs.
            let evidence = evidence(passed, failed);
            let mut score = router::preference(&self.team.quality, kind, model) + evidence;
            let gaps = self
                .history
                .gaps
                .get(&(model.clone(), kind.into()))
                .copied()
                .unwrap_or(0);
            let mut continuity = 0;
            if self.team.quality == "auto" {
                // A missing requirement is weaker evidence than a failed test.
                score -= 24 * gaps / (2 + gaps + passed);
                if let Some((prior, stalled)) = self.previous.filter(|_| self.repair_from.is_none())
                {
                    if model == prior {
                        continuity = if stalled {
                            -55
                        } else {
                            14 + self.history.adjustments.get(model).copied().unwrap_or(0)
                        };
                        score += continuity;
                    }
                }
            }
            if cached {
                score += 100
            }
            if self.team.quality != "quality"
                && price > self.available / (self.remaining.max(1) as u64)
            {
                score -= 24
            }
            if self.repair_from == Some(model.as_str()) {
                score -= 65
            }
            if self.team.quality == "economy" && price > 0 {
                score -= 60
            }
            options.push(Candidate {
                model: model.clone(),
                price,
                cached,
                passed,
                failed,
                score,
                gaps,
                continuity,
                signal: None,
                prediction: None,
            });
        }
        let context = if self.history.learn {
            TaskContext::new(self.check, self.files, task)
        } else {
            None
        };
        let mut baseline = None;
        if let Some(ctx) = context.as_ref().filter(|_| self.team.quality == "auto") {
            let original = options
                .iter()
                .filter(|c| c.price <= self.available)
                .min_by(|a, b| order(a).cmp(&order(b)))
                .map(|c| c.model.clone());
            self.history.trials.tune(
                ctx,
                kind,
                self.repair_from.is_some(),
                self.available,
                &mut options,
            );
            if options.iter().any(|c| c.signal.is_some()) {
                baseline = original;
            }
        }
        let stamp = if self.history.learn
            && self.team.quality == "auto"
            && !matches!(self.check, "git" | "")
        {
            let original = options
                .iter()
                .filter(|c| c.price <= self.available)
                .min_by_key(|c| order(c))
                .map(|c| c.model.clone());
            let mut changed = false;
            for c in options
                .iter_mut()
                .filter(|c| !c.cached && c.price <= self.available)
            {
                let prediction =
                    self.history
                        .book
                        .predict(c, kind, self.check, self.repair_from.is_some());
                c.score += prediction.points;
                changed |= prediction.points != 0;
                c.prediction = Some(prediction);
            }
            if changed && baseline.is_none() {
                baseline = original
            }
            let mut names = self.files.to_vec();
            names.sort();
            Some((
                self.check.to_owned(),
                editor::digest(
                    json!([names, task.split_whitespace().collect::<Vec<_>>()]).to_string(),
                ),
            ))
        } else {
            None
        };
        options.sort_by(|a, b| order(a).cmp(&order(b)));
        let best=options.iter().find(|c|c.price<=self.available).ok_or_else(||
            format!("Шаг {} · нет доступного исполнителя в пределах бюджета и файлов / No eligible worker",wave+1))?;
        Ok(Pick {
            stamp,
            wave,
            context,
            baseline,
            paid: None,
            kind: kind.into(),
            model: best.model.clone(),
            price: best.price,
            cached: best.cached,
            repair: self.repair_from.is_some(),
            available: self.available,
            options,
            before: String::new(),
            after: String::new(),
            cache_key: None,
            verdict: "pending".into(),
        })
    }
}
impl Board {
    pub(super) fn dispatch(
        &mut self,
        e: &Engine,
        j: &Job,
        keys: &Keys,
        task: &str,
        fix: Option<&mut repair::Target>,
    ) -> Res<()> {
        let Some(link) = self.spec.road.as_ref() else {
            return Ok(());
        };
        let Some(team) = link.team.as_ref() else {
            return Ok(());
        };
        roadmap::allowed(e, link)?;
        if roadmap::policy(e, &j.project)? != link.policy {
            return Err("Правила изменились / Policy changed".into());
        }
        let wave = fix.as_ref().map_or(self.cursor, |t| t.owner.wave);
        // Keep the worker identity when recovering a finished receipt.
        if fix.is_none()
            && !self.pending.is_empty()
            && self.pending_key == wave_key(j, self, &[task.into()])
            && saved_worker(e, j, self, &self.pending_key, 0, task)?.is_some()
        {
            return Ok(());
        }
        let mut history = History::with_current(e, &j.project, &self.picks)?;
        if history.learn {
            history.adjustments.clone_from(&link.adjustments);
        }
        let files = if let Some(t) = &fix {
            if link.files.contains(&t.path) {
                std::slice::from_ref(&t.path)
            } else {
                &[]
            }
        } else {
            link.files.as_slice()
        };
        let prior;
        let previous = if let Some(last) = self.picks.iter().rev().find(|p| p.verdict != "pending")
        {
            Some((last.model.as_str(), last.verdict == "unchanged"))
        } else if team.quality == "auto" && !link.prior.is_empty() {
            prior = e.get(&link.prior)?;
            prior.metadata["picks"]
                .as_array()
                .and_then(|v| v.last())
                .and_then(|p| Some((p["model"].as_str()?, p["verdict"] == "unchanged")))
        } else {
            None
        };
        let mut pick = Round {
            check: &self.spec.check,
            previous,
            project: &j.project,
            dir: Path::new(&j.work),
            goal: &self.spec.goal(),
            team,
            files,
            available: self.ceiling.saturating_sub(advisors::used(e)?),
            keys,
            history: &history,
            repair_from: fix.as_ref().map(|t| t.owner.model.as_str()),
            allow_cache: true,
            remaining: link.future + self.waves.len().saturating_sub(wave),
        }
        .rank(e, wave, task)?;
        pick.before = editor::digest(&j.diff);
        if let Some(t) = fix {
            t.owner.model = pick.model.clone()
        } else {
            self.live.resize_with(self.waves.len(), Vec::new);
            self.live[wave] = vec![pick.model.clone()];
        }
        self.picks.push(pick);
        Ok(())
    }
    // Never blame a specific author for a combined, multi-step failure.
    // Avoid replaying an edit only when it is the entire candidate patch.
    pub(super) fn reject_control(&mut self, e: &Engine) -> Res<()> {
        if self.spec.road.as_ref().is_some_and(|l| l.count == 1)
            && self.picks.len() == 1
            && !self.accept.spent
        {
            self.mark_gap(e, 0)?;
            if self.picks[0].verdict == "gap" {
                self.picks[0].verdict = "control".into();
            }
        }
        Ok(())
    }
    // A passing test run is weak evidence when the agreed outcome is missing.
    // Do not reward it or replay that exact edit. Do not assign a test failure
    // either: the reviewer can be mistaken.
    pub(super) fn mark_gap(&mut self, e: &Engine, wave: usize) -> Res<()> {
        for pick in self
            .picks
            .iter_mut()
            .filter(|p| p.wave == wave && matches!(p.verdict.as_str(), "passed" | "format"))
        {
            pick.verdict = "gap".into();
            if let Some(key) = &pick.cache_key {
                e.db.lock()
                    .unwrap()
                    .execute("DELETE FROM reviews WHERE hash=?", [key])
                    .map_err(err)?;
            }
        }
        Ok(())
    }
    pub(super) fn record_gate(
        &mut self,
        e: &Engine,
        j: &Job,
        passed: bool,
        symptom: &str,
    ) -> Res<()> {
        let Some(pick) = self.picks.last_mut() else {
            return Ok(());
        };
        if pick.wave + 1 != self.cursor || pick.verdict != "pending" {
            return Ok(());
        }
        let digest = editor::digest(&j.diff);
        pick.after = editor::digest(format!("{}:{}:{}", j.base, self.spec.check, digest));
        pick.verdict = if pick.before == digest {
            "unchanged"
        } else if self.spec.check == "git" {
            if passed {
                "format"
            } else {
                "invalid"
            }
        } else if passed {
            "passed"
        } else if matches!(symptom, "assertion" | "syntax" | "types") {
            "failed"
        } else {
            "unrated"
        }
        .into();
        // Workers cache well-formed edits before integration. Discard only
        // this exact request on deterministic rejection, never on a missing tool.
        if matches!(pick.verdict.as_str(), "failed" | "invalid" | "unchanged") {
            if let Some(key) = &pick.cache_key {
                e.db.lock()
                    .unwrap()
                    .execute("DELETE FROM reviews WHERE hash=?", [key])
                    .map_err(err)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn auto_keeps_a_close_worker_then_responds_to_stalls_and_missed_goals() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("repo");
        fs::create_dir(&root).unwrap();
        ws::init(&root, true).unwrap();
        let e = Engine::open(d.path().join("db")).unwrap();
        let project = e.register(&root).unwrap();
        let keys = Keys::from([("Claude".into(), "offline".into())]);
        let team = Team {
            models: vec!["Codex".into(), "Claude".into()],
            quality: "auto".into(),
            cap: 250000,
            repair: false,
        };
        let files = vec!["price.js".into()];
        let choose = |history: &History, previous, available| {
            Round {
                check: "python",
                project: &project,
                dir: &root,
                goal: "discount",
                team: &team,
                files: &files,
                available,
                keys: &keys,
                history,
                repair_from: None,
                allow_cache: true,
                remaining: 1,
                previous,
            }
            .rank(&e, 0, "Test price.js")
            .unwrap()
        };
        let mut h = History::load(&e, &project).unwrap();
        let mut pick = choose(&h, None, team.cap);
        assert_eq!(pick.model, "Claude");
        assert_eq!(choose(&h, Some(("Codex", false)), team.cap).model, "Codex");
        assert_eq!(choose(&h, Some(("Claude", true)), team.cap).model, "Codex");
        assert_eq!(choose(&h, Some(("Codex", true)), 0).model, "Codex");
        pick.verdict = "gap".into();
        for n in 1..=2 {
            pick.after = n.to_string();
            h.include(&[pick.clone(), pick.clone()]);
        }
        let next = choose(&h, None, team.cap);
        assert_eq!(next.model, "Codex");
        assert_eq!(next.options[1].gaps, 2);
        assert_eq!(next.options[1].failed, 0);
    }
    #[test]
    fn verified_history_changes_a_pick_and_respects_forgetting() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("repo");
        fs::create_dir(&root).unwrap();
        ws::init(&root, true).unwrap();
        let e = Engine::open(d.path().join("db")).unwrap();
        let project = e.register(&root).unwrap();
        let keys = Keys::from([
            ("Claude".into(), "offline".into()),
            ("Gemini".into(), "offline".into()),
        ]);
        let team = Team {
            models: vec!["Claude".into(), "Gemini".into(), "Codex".into()],
            quality: "balanced".into(),
            cap: 250000,
            repair: true,
        };
        let files = vec!["price.js".into()];
        let choose = |e: &Engine, history: &History, repair_from: Option<&str>| {
            Round {
                check: "python",
                previous: None,
                project: &project,
                dir: &root,
                goal: "Test price",
                team: &team,
                files: &files,
                available: team.cap,
                keys: &keys,
                history,
                repair_from,
                allow_cache: true,
                remaining: 1,
            }
            .rank(e, 0, "Test price.js")
            .unwrap()
        };
        let mut pick = choose(&e, &History::load(&e, &project).unwrap(), None);
        assert_eq!(pick.model, "Claude");
        assert_eq!(
            choose(&e, &History::load(&e, &project).unwrap(), Some("Claude")).model,
            "Gemini"
        );
        pick.verdict = "failed".into();
        pick.after = "patch-A".into();
        let mut duplicate = pick.clone();
        duplicate.cached = true;
        duplicate.after = "cached".into();
        let j = Job {
            id: "one".into(),
            mode: "mission".into(),
            project: project.clone(),
            stage: "paused".into(),
            diff: "example".into(),
            metadata: json!({"spec":{"check":"python","road":{"team":team}},"check_failed":true,"picks":[pick,pick,duplicate]}),
            ..Default::default()
        };
        e.save(&j, true).unwrap();
        drop(e);
        let reopened = Engine::open(d.path().join("db")).unwrap();
        let history = History::load(&reopened, &project).unwrap();
        assert_eq!(
            history.counts.get(&("Claude".into(), "tests".into())),
            Some(&(0, 1))
        );
        assert_eq!(choose(&reopened, &history, None).model, "Codex");
        reopened
            .db
            .lock()
            .unwrap()
            .execute("UPDATE evidence SET hidden=1", [])
            .unwrap();
        assert_eq!(
            choose(
                &reopened,
                &History::load(&reopened, &project).unwrap(),
                None
            )
            .model,
            "Claude"
        );
    }
}
