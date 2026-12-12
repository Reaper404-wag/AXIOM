//! Re-price only unfinished assignments against the integrated checkout.
//! Never increase file access, substitute Codex, or change a completed step.
use super::*;

#[derive(Clone, Serialize, Deserialize, Debug)]
pub(super) struct Switch {
    pub at: usize,
    pub wave: usize,
    pub slot: usize,
    pub from: String,
    pub to: String,
    pub old_price: u64,
    pub new_price: u64,
}

impl Board {
    pub(super) fn model(&self, wave: usize, slot: usize) -> Option<&str> {
        self.live.get(wave)?.get(slot).map(String::as_str)
    }

    pub(super) fn reprice(&mut self, e: &Engine, j: &Job, keys: &Keys) -> Res<()> {
        if self.spec.alternates.is_empty() || !self.pending.is_empty() {
            return Ok(());
        }
        let route = self.route().cloned().ok_or("Missing approved plan")?;
        if self.live.is_empty() {
            self.live = route
                .groups
                .iter()
                .map(|g| g.iter().map(|s| s.author.model.clone()).collect())
                .collect();
        }
        let available = self
            .ceiling
            .saturating_sub(advisors::used(e)?)
            .saturating_sub(route.acceptance_floor.unwrap_or(0));
        let mut assignments = Vec::new();
        let mut positions = Vec::new();
        let mut touched = BTreeSet::new();
        let mut selected = 0u64;
        let mut blocked = false;
        for (wave, group) in route.groups.iter().enumerate().skip(self.cursor) {
            for (slot, source) in group.iter().enumerate() {
                if source.author.model == "Codex" {
                    continue;
                }
                let current = self.model(wave, slot).ok_or("Incomplete live plan")?;
                let mut step = source.clone();
                let files = &source.author.files;
                let scope = author::load(Path::new(&j.work), files)?;
                let body = compact::packet(
                    &scope,
                    &self.spec.goal(),
                    &self.waves[wave][slot],
                    &self.spec.excerpt,
                    self.spec.compact,
                )
                .body;
                // Future edits to these paths invalidate today's cache lookup.
                let cache = self.spec.cache && !files.iter().any(|f| touched.contains(f));
                touched.extend(files.iter().cloned());
                step.options.retain(|c| {
                    c.model != "Codex"
                        && (c.model == source.author.model
                            || self.spec.alternates.contains(&c.model))
                        && keys.get(&c.model).is_some_and(|k| !k.trim().is_empty())
                });
                for c in &mut step.options {
                    let ticket = advisors::Ticket::prepare(
                        e,
                        &j.project,
                        &c.model,
                        &keys[&c.model],
                        &body,
                        cache,
                    )?;
                    c.price = ticket.price;
                    c.cached = ticket.hit();
                    // Minimize changes first. Break ties with the original quality ranking.
                    c.score = c.score.clamp(-300, 300) + if c.model == current { 40000 } else { 0 };
                }
                let price = step
                    .options
                    .iter()
                    .find(|c| c.model == current)
                    .map(|c| c.price);
                blocked |= price.is_none();
                selected = selected.saturating_add(price.unwrap_or(0));
                positions.push((wave, slot, price.unwrap_or(0)));
                assignments.push(step);
            }
        }
        let reroute = blocked || selected > available;
        if reroute {
            router::choose(&mut assignments, available, false).map_err(|_| {
                "План не помещается в остаток бюджета / Budget insufficient for remaining plan"
            })?;
        }
        self.projected = vec![0; route.groups.len()];
        for (step, (wave, slot, old_price)) in assignments.iter().zip(positions) {
            let previous = &mut self.live[wave][slot];
            if reroute && *previous != step.author.model {
                let new_price = step
                    .options
                    .iter()
                    .find(|c| c.model == step.author.model)
                    .ok_or("Missing choice")?
                    .price;
                self.switches.push(Switch {
                    at: self.cursor,
                    wave,
                    slot,
                    from: previous.clone(),
                    to: step.author.model.clone(),
                    old_price,
                    new_price,
                });
                *previous = step.author.model.clone();
            }
            self.projected[wave] += step
                .options
                .iter()
                .find(|c| c.model == *previous)
                .ok_or("Missing price")?
                .price;
        }
        Ok(())
    }
}
