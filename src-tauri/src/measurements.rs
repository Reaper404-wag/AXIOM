//! Quota feedback stays on this device. A missing update is not a zero-cost call.
use super::*;

pub fn init(db: &Connection) -> Res<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS quota_feedback(
  project TEXT, owner TEXT, job TEXT, id TEXT, account TEXT, role TEXT, forecast INTEGER,
  actual INTEGER, status TEXT, reserve_ok INTEGER, UNIQUE(project,job));
  CREATE INDEX IF NOT EXISTS quota_group ON quota_feedback(project,id,account,role);",
    )
    .map_err(err)
}

pub(super) fn adjust(
    e: &Engine,
    path: &str,
    id: &str,
    account: &str,
    kind: &str,
    mut rate: capacity::Rate,
) -> Res<capacity::Rate> {
    if path.is_empty() || account.is_empty() {
        return Ok(rate);
    }
    let db = e.db.lock().unwrap();
    if !memory::enabled(&db, path)? {
        return Ok(rate);
    }
    let mut q = db
        .prepare(
            "SELECT actual,forecast FROM quota_feedback f
 LEFT JOIN evidence v ON v.job=f.owner AND v.project=f.project
 WHERE f.project=? AND f.id=? AND f.account=? AND role=? AND status='ok' AND coalesce(v.hidden,0)=0
 ORDER BY f.rowid DESC LIMIT 12",
        )
        .map_err(err)?;
    let rows = q
        .query_map(params![path, id, account, kind], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        })
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    if rows.len() >= 3 {
        let mut actual = rows.iter().map(|(a, _)| *a).collect::<Vec<_>>();
        actual.sort_unstable();
        let n = rows.len() as i64;
        let bias = rows.iter().map(|(a, p)| a - p).sum::<i64>() / n;
        let base = actual[(3 * actual.len() - 1) / 4].max(1);
        // Correct repeated underestimates conservatively. Never shrink the admission guard.
        rate.typical = (base + bias.clamp(0, 2)).clamp(1, rate.guard - 1);
        rate.samples = actual.len();
        rate.uncertainty = (rows.iter().map(|(a, p)| (a - p).abs()).sum::<i64>() / n).clamp(0, 5);
    }
    Ok(rate)
}

pub(super) fn save(slot: &Slot<'_>, j: &Job, completed: bool) -> Res<()> {
    let m = &j.meter;
    if j.response_id.is_empty() || j.id.is_empty() || j.project.is_empty() || m.forecast <= 0 {
        return Ok(());
    }
    let busy = slot
        .e
        .slots
        .lock()
        .unwrap()
        .get(&slot.key)
        .is_some_and(|s| s.overlap);
    let status = if busy {
        "overlap"
    } else if m.changed {
        "reset"
    } else if !m.observed || m.identity.is_empty() || m.initial.is_none() || j.remaining.is_none() {
        "missing"
    } else if !completed {
        "interrupted"
    } else {
        "ok"
    };
    let used = if status == "ok" {
        m.initial
            .zip(j.remaining)
            .map(|(a, b)| a - b)
            .filter(|n| (0..=100).contains(n))
    } else {
        None
    };
    let status = if status == "ok" && used.is_none() {
        "reset"
    } else {
        status
    };
    let owner = if matches!(j.mode.as_str(), "ask" | "worker" | "plan") && !j.source.is_empty() {
        &j.source
    } else {
        &j.id
    };
    let mut db = slot.e.db.lock().unwrap();
    let tx = db.transaction().map_err(err)?;
    // Safety history is independent of optional project learning.
    if let Some(cost) = used {
        tx.execute(
            "INSERT INTO quota_samples VALUES(?,?,?)",
            params![slot.id, role(j), cost],
        )
        .map_err(err)?;
        tx.execute("DELETE FROM quota_samples WHERE rowid NOT IN (SELECT rowid FROM quota_samples ORDER BY rowid DESC LIMIT 300)",[]).map_err(err)?;
    }
    if memory::enabled(&tx, &j.project)? {
        let safe = if matches!(status, "ok" | "interrupted") {
            j.remaining.map(|n| n > i64::from(j.reserve))
        } else {
            None
        };
        tx.execute(
            "INSERT OR REPLACE INTO quota_feedback VALUES (?,?,?,?,?,?,?,?,?,?)",
            params![
                j.project,
                owner,
                j.id,
                slot.id,
                m.identity,
                role(j),
                m.forecast,
                used,
                status,
                safe
            ],
        )
        .map_err(err)?;
        tx.execute("DELETE FROM quota_feedback WHERE project=?1 AND rowid NOT IN (SELECT rowid FROM quota_feedback WHERE project=?1 ORDER BY rowid DESC LIMIT 500)",[&j.project]).map_err(err)?;
    }
    tx.commit().map_err(err)
}

pub fn report(db: &Connection, path: &str) -> Res<Value> {
    let mut q=db.prepare("SELECT f.role,f.forecast,f.actual,f.status,f.reserve_ok,coalesce(p.label,'Codex'),f.owner
 FROM quota_feedback f LEFT JOIN profiles p ON f.id=p.id LEFT JOIN evidence v ON v.project=f.project AND v.job=f.owner
 WHERE f.project=? AND coalesce(v.hidden,0)=0 ORDER BY f.rowid DESC LIMIT 100").map_err(err)?;
    let mut list = vec![];
    let mut measured = 0;
    let mut error = 0;
    let mut within = 0;
    let mut known = 0;
    let mut reasons = BTreeMap::<String, usize>::new();
    let mut runs = BTreeMap::<String, (bool, bool)>::new();
    let mut rows = q.query([path]).map_err(err)?;
    while let Some(row) = rows.next().map_err(err)? {
        let expected: i64 = row.get(1).map_err(err)?;
        let actual: Option<i64> = row.get(2).map_err(err)?;
        let status: String = row.get(3).map_err(err)?;
        let safe: Option<bool> = row.get(4).map_err(err)?;
        let entry = runs.entry(row.get(6).map_err(err)?).or_insert((true, true));
        entry.0 &= status == "ok";
        entry.1 &= safe == Some(true);
        if let Some(a) = actual {
            measured += 1;
            error += (a - expected).abs();
        } else {
            *reasons.entry(status.clone()).or_default() += 1;
        }
        if let Some(ok) = safe {
            known += 1;
            within += i64::from(ok);
        }
        if list.len() < 8 {
            list.push(json!({"role":row.get::<_,String>(0).map_err(err)?,"expected":expected,"actual":actual,"status":status,"safe":safe,"profile":row.get::<_,String>(5).map_err(err)?}))
        }
    }
    Ok(
        json!({"recent":list,"measured":measured,"absolute":error,"safe":within,"known":known,"excluded":reasons,
 "runs":runs.len(),"complete":runs.values().filter(|v|v.0).count(),"protected":runs.values().filter(|v|v.0&&v.1).count()}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_complete_observations_adjust_this_account_and_project() {
        let d = tempfile::tempdir().unwrap();
        let e = Engine::open(d.path().join("db")).unwrap();
        let slot = Slot {
            e: &e,
            key: "key".into(),
            id: "default".into(),
            reserved: 5,
        };
        let path = "fixture";
        let event = |used: i64| json!({"rateLimits":{"primary":{"usedPercent":used}}});
        for n in 0..7 {
            let mut j = Job {
                project: path.into(),
                id: format!("j{n}"),
                response_id: "T".into(),
                reserve: 20,
                mode: "ask".into(),
                source: "parent".into(),
                ..Default::default()
            };
            j.meter.identity = "private-account".into();
            j.meter.forecast = 1;
            j.meter.update(&event(9), true);
            j.remaining = j.meter.update(&event(10), false);
            j.meter.begin_turn();
            if n == 6 {
                j.meter.update(&json!({"rateLimits":{"primary":{"usedPercent":10},"secondary":{"usedPercent":20}}}),true);
            }
            if n != 3 {
                j.remaining = j.meter.update(&event(if n == 4 { 2 } else { 17 }), false);
            }
            save(&slot, &j, n != 5).unwrap();
        }
        let rate = capacity::rate(&e, "default", "read").unwrap();
        let adjusted = |p: &str, a: &str| adjust(&e, p, "default", a, "read", rate).unwrap();
        let next = adjusted(path, "private-account");
        assert_eq!(
            (next.typical, next.samples, next.uncertainty, next.guard),
            (8, 3, 5, 9)
        );
        assert_eq!(adjusted("other", "private-account").typical, 1);
        assert_eq!(adjusted(path, "other").typical, 1);
        let r = report(&e.db.lock().unwrap(), path).unwrap();
        assert_eq!(r["measured"], 3, "{r}");
        assert_eq!(r["absolute"], 18);
        assert_eq!(r["complete"], 0);
        assert_eq!(
            r["excluded"],
            json!({"missing":1,"interrupted":1,"reset":2})
        );
        assert!(!r.to_string().contains("private-account"));
        e.db.lock()
            .unwrap()
            .execute("INSERT OR REPLACE INTO learning VALUES (?,0)", [path])
            .unwrap();
        assert_eq!(adjusted(path, "private-account").typical, 1);
    }
}
