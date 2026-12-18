//! Same account eligibility, cost model and chooser for previews and real calls.
//! Percentages belong to one account only. Never pool different plan limits.
use super::*;

pub fn kind(task: &str) -> &'static str {
    match code_map::intent(task) {
        "docs" => "docs",
        "tests" => "tests",
        _ => "edit",
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Rate {
    pub guard: i64,
    pub typical: i64,
    pub samples: usize,
    pub uncertainty: i64,
}
fn estimate(mut drops: Vec<i64>, role: &str) -> Rate {
    drops.sort_unstable();
    let n = drops.len();
    let prior = match role {
        "read" => 1,
        "docs" => 2,
        "tests" => 3,
        _ => 4,
    };
    let typical = if n < 3 {
        prior
    } else {
        drops[(3 * n - 1) / 4].max(1)
    };
    let guard = (drops.last().copied().unwrap_or_default() + 2)
        .clamp(if role == "read" { 3 } else { 5 }, 30)
        .max(typical + 1);
    Rate {
        guard,
        typical,
        samples: n,
        uncertainty: 0,
    }
}
pub(super) fn rate(e: &Engine, id: &str, role: &str) -> Res<Rate> {
    let db = e.db.lock().unwrap();
    let mut q=db.prepare("SELECT used FROM quota_samples WHERE id=? AND role=? AND used BETWEEN 0 AND 100 ORDER BY rowid DESC LIMIT 8").map_err(err)?;
    let drops = q
        .query_map(params![id, role], |r| r.get(0))
        .map_err(err)?
        .collect::<Result<Vec<i64>, _>>()
        .map_err(err)?;
    let safety = estimate(drops, role);
    Ok(Rate {
        guard: safety.guard,
        ..estimate(vec![], role)
    })
}

#[derive(Clone)]
pub(super) struct Account {
    pub profile: Profile,
    pub key: String,
    plan: String,
    left: i64,
    reset: Option<u64>,
    pub held: i64,
    spent: i64,
    calls: usize,
    rates: BTreeMap<&'static str, Rate>,
}
impl Account {
    pub fn price(&self, role: &str) -> Rate {
        self.rates[role]
    }
    fn free(&self, reserve: u8) -> i64 {
        self.left - self.held - self.spent - i64::from(reserve)
    }
    fn charge(&mut self, role: &str, stress: bool) -> i64 {
        let r = self.price(role);
        let units = if stress { r.guard } else { r.typical };
        self.spent += units;
        self.calls += 1;
        units
    }
}
pub(super) fn pool(
    e: &Engine,
    project: &str,
    profiles: Vec<Profile>,
    readings: &BTreeMap<String, Meter>,
    single_fast: bool,
    active: &BTreeMap<String, Active>,
) -> Res<Vec<Account>> {
    let mut result = vec![];
    let mut seen = BTreeSet::new();
    for p in profiles {
        let (key, left, plan, reset) = if single_fast {
            // Only the unpinned default can use the fast path. The provider handshake
            // still verifies its actual windows and guard before creating a thread.
            ("default".to_owned(), 100, String::new(), None)
        } else {
            let Some(m) = readings.get(&p.id) else {
                continue;
            };
            if m.identity.is_empty() || (!p.pin.is_empty() && m.identity != p.pin) {
                continue;
            }
            let Some(left) = m.left() else { continue };
            if !seen.insert(m.identity.clone()) {
                continue;
            }
            let reset = m
                .windows
                .iter()
                .filter(|w| w.left == left)
                .filter_map(|w| w.reset)
                .min();
            (m.identity.clone(), left, m.plan.clone(), reset)
        };
        let mut rates = BTreeMap::new();
        for role in ["edit", "read", "docs", "tests"] {
            let base = rate(e, &p.id, role)?;
            let estimate = if single_fast {
                base
            } else {
                measurements::adjust(e, project, &p.id, &key, role, base)?
            };
            rates.insert(role, estimate);
        }
        let held = active.get(&key).map_or(0, |v| v.held)
            + if p.id == "default" && !single_fast {
                active.get("default").map_or(0, |v| v.held)
            } else {
                0
            };
        result.push(Account {
            profile: p,
            key,
            plan,
            left,
            reset,
            held,
            spent: 0,
            calls: 0,
            rates,
        });
    }
    Ok(result)
}

// Protect the only profile able to handle the following step. Among safe
// alternatives maximize projected calls of the current type. Prefer an
// earlier reset only as a tie breaker, never count a future refill.
pub(super) fn choose(
    pool: &[Account],
    reserve: u8,
    role: &str,
    next: Option<&str>,
) -> Option<usize> {
    let sole = next.and_then(|k| {
        let mut suitable = pool
            .iter()
            .enumerate()
            .filter(|(_, a)| a.free(reserve) > a.price(k).guard);
        let (i, a) = suitable.next()?;
        (suitable.next().is_none() && a.free(reserve) - a.price(role).typical <= a.price(k).guard)
            .then_some(i)
    });
    pool.iter()
        .enumerate()
        .filter_map(|(i, a)| {
            let price = a.price(role);
            let free = a.free(reserve) - price.guard;
            (free > 0).then_some((
                (
                    sole != Some(i),
                    free * 1000 / (price.typical * 2 + price.uncertainty),
                    std::cmp::Reverse(a.reset.unwrap_or(u64::MAX)),
                    std::cmp::Reverse(i),
                ),
                i,
            ))
        })
        .max_by_key(|(score, _)| *score)
        .map(|(_, i)| i)
}

#[derive(Serialize)]
pub struct Step {
    pub batch: usize,
    pub phase: usize,
    pub step: usize,
    pub model: String,
    pub kind: &'static str,
    pub api: u64,
    pub expected: u64,
}
fn dry_run(
    accounts: &mut [Account],
    steps: &[Step],
    reserve: u8,
    mut budget: u64,
    stress: bool,
) -> (usize, Vec<Value>, usize) {
    let mut covered = 0;
    let mut rows = Vec::new();
    let mut cold = 0;
    for (i, s) in steps.iter().enumerate() {
        if s.model != "Codex" {
            if s.api > budget {
                break;
            }
            budget -= s.api;
            if !stress {
                rows.push(json!({"work":s}));
            }
            covered += 1;
            continue;
        }
        let next = steps
            .get(i + 1)
            .filter(|n| n.model == "Codex" && n.batch == s.batch && n.phase == s.phase)
            .map(|n| n.kind);
        let Some(index) = choose(accounts, reserve, s.kind, next) else {
            break;
        };
        let a = &mut accounts[index];
        let rate = a.price(s.kind);
        if rate.samples < 3 {
            cold += 1
        }
        let cost = a.charge(s.kind, stress);
        if !stress {
            rows.push(json!({"work":s,"name":a.profile.name,"cost":cost,"left":a.left-a.spent-a.held,"samples":rate.samples}));
        }
        covered += 1;
    }
    (covered, rows, cold)
}
// Price the suffix separately. A hypothetical full refresh is never counted
// as available now, and no calendar time is inferred from a single window.
fn suffix(accounts: &[Account], steps: &[Step], reserve: u8) -> (Vec<Value>, usize, usize) {
    let mut pool = accounts.to_vec();
    let mut rows = vec![];
    let mut rounds = 0;
    let mut cold = 0;
    while rows.len() < steps.len() {
        let (count, more, defaults) =
            dry_run(&mut pool, &steps[rows.len()..], reserve, u64::MAX, false);
        rows.extend(more);
        cold += defaults;
        if rows.len() == steps.len() || pool.is_empty() || (count == 0 && rounds > 0) {
            break;
        }
        for a in &mut pool {
            a.left = 100;
            a.held = 0;
            a.spent = 0;
        }
        rounds += 1;
    }
    (rows, rounds, cold)
}
pub async fn project(
    e: &Engine,
    path: &str,
    reserve: u8,
    steps: &[Step],
    budget: u64,
) -> Res<Value> {
    let count = steps.iter().filter(|s| s.model == "Codex").count();
    let profiles = if count == 0 {
        Vec::new()
    } else {
        eligible(e, path)?
    };
    let total = profiles.len();
    let readings = inspect(&e.home, &profiles).await;
    let mut accounts = pool(
        e,
        path,
        profiles,
        &readings,
        false,
        &e.slots.lock().unwrap(),
    )?;
    let (stress, _, _) = dry_run(&mut accounts.clone(), steps, reserve, budget, true);
    let (covered, mut rows, cold) = dry_run(&mut accounts, steps, reserve, budget, false);
    let (later, rounds, defaults) = suffix(&accounts, &steps[covered..], reserve);
    rows.extend(later);
    let cold = cold + defaults;
    let breakdown = accounts
        .iter()
        .map(|a| {
            json!({
            "name":a.profile.name,"plan":a.plan,"left":a.left,"held":a.held,"cost":a.spent,
            "after":a.left-a.spent-a.held,"calls":a.calls,"reset":a.reset,
            "demand":rows.iter().filter(|v|v["name"]==a.profile.name).filter_map(|v|v["cost"].as_i64()).sum::<i64>()
            })
        })
        .collect::<Vec<_>>();
    Ok(
        json!({"at":now(),"reserve":reserve,"total":steps.len(),"codex":count,
 "covered":covered,"rounds":rounds,"stress":stress,"blocked":steps.get(covered),"cold":cold,
 "unavailable":total-accounts.len(),"profiles":breakdown,"rows":rows}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn account(name: &str, left: i64) -> Account {
        let rates = ["edit", "docs", "tests", "read"]
            .into_iter()
            .map(|k| (k, estimate(vec![], k)))
            .collect();
        Account {
            profile: Profile {
                id: name.into(),
                name: name.into(),
                enabled: true,
                kind: "codex".into(),
                pin: String::new(),
            },
            key: name.into(),
            left,
            plan: "plus".into(),
            reset: None,
            rates,
            spent: 0,
            held: 0,
            calls: 0,
        }
    }
    fn work(kind: &'static str) -> Step {
        Step {
            batch: 1,
            phase: 1,
            step: 1,
            model: "Codex".into(),
            api: 0,
            expected: 0,
            kind,
        }
    }
    #[test]
    fn observed_rates_are_role_specific_and_guarded() {
        assert_eq!(estimate(vec![0, 0], "edit").typical, 4);
        assert_eq!(estimate(vec![0, 0, 0], "read").typical, 1);
        let r = estimate(vec![8, 1, 6, 9, 2, 3, 7, 5], "edit");
        assert_eq!((r.guard, r.typical), (11, 7));
        assert_eq!(estimate(vec![40; 4], "tests").guard, 41);
        assert_eq!(kind("Покрой тестами main.rs"), "tests");
        assert_eq!(kind("README update"), "docs");
    }
    #[test]
    fn preserve_only_account_for_next_step() {
        let mut p = vec![account("A", 30), account("B", 26)];
        p[0].rates.insert("edit", estimate(vec![7; 3], "edit"));
        p[1].rates.insert("edit", estimate(vec![8; 3], "edit"));
        assert_eq!(choose(&p, 20, "docs", None), Some(0));
        assert_eq!(choose(&p, 20, "docs", Some("edit")), Some(1));
        let (n, rows, _) = dry_run(&mut p, &[work("docs"), work("edit")], 20, 0, false);
        assert_eq!(n, 2);
        assert_eq!(rows[0]["name"], "B");
        assert_eq!(rows[1]["name"], "A");
        assert!(p.iter().all(|a| a.free(20) > 0));
    }
    #[test]
    fn fewer_points_can_buy_more_tasks() {
        let mut p = vec![account("A", 80), account("B", 55)];
        p[0].rates.insert("edit", estimate(vec![10; 4], "edit"));
        p[1].rates.insert("edit", estimate(vec![2; 4], "edit"));
        assert_eq!(choose(&p, 20, "edit", None), Some(1));
        p[1].held = 30;
        assert_eq!(choose(&p, 20, "edit", None), Some(0));
    }
    #[test]
    fn prefix_never_borrows_a_future_reset_or_api_budget() {
        let mut p = vec![account("A", 30)];
        let steps = vec![work("edit"), work("edit"), work("edit")];
        let (n, _, _) = dry_run(&mut p.clone(), &steps, 20, 0, true);
        assert_eq!(n, 1);
        let (n, _, _) = dry_run(&mut p, &steps, 20, 0, false);
        assert_eq!(n, 2);
        let (later, rounds, cold) = suffix(&p, &steps[n..], 20);
        assert_eq!((later.len(), rounds, cold), (1, 1, 1));
        assert_eq!(p[0].spent, 8);
        let paid = Step {
            model: "Claude".into(),
            api: 5,
            ..work("edit")
        };
        let (n, _, _) = dry_run(&mut p, &[paid, work("docs")], 20, 4, false);
        assert_eq!(n, 0);
        assert!(suffix(&p, &steps, 95).0.is_empty());
        assert!(suffix(&[], &steps, 20).0.is_empty());
    }
    #[test]
    fn duplicates_and_account_drift_never_add_capacity() {
        let d = tempfile::tempdir().unwrap();
        let e = Engine::open(d.path().join("db")).unwrap();
        let mut profiles = vec![
            account("a", 80).profile,
            account("b", 80).profile,
            account("c", 80).profile,
        ];
        profiles[2].pin = "approved".into();
        let readings = profiles
            .iter()
            .map(|p| {
                let mut m = Meter {
                    identity: if p.id == "c" { "changed" } else { "same" }.into(),
                    ..Default::default()
                };
                m.update(&json!({"rateLimits":{"primary":{"usedPercent":20}}}), true);
                (p.id.clone(), m)
            })
            .collect();
        assert_eq!(
            pool(&e, "", profiles, &readings, false, &BTreeMap::new())
                .unwrap()
                .len(),
            1
        );
    }
}
