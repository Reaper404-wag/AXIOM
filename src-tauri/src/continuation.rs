//! Accounting for a mission and all its continuations, including older branches.
use super::*;

#[derive(Default, Serialize, Debug)]
pub struct Totals {
    pub spent: u64,
    pub held: u64,
    pub launches: u64,
    pub replays: u64,
    pub followups: u64,
}

pub fn totals(e: &Engine, id: &str) -> Res<Totals> {
    let db = e.db.lock().unwrap();
    // Only mission parents own charges. Workers have receipts for display.
    let sql = r#"WITH RECURSIVE
    ancestors(id,source) AS (
      SELECT id,coalesce(json_extract(data,'$.source'),'') FROM jobs WHERE id=?1 AND json_extract(data,'$.mode')='mission'
      UNION
      SELECT j.id,coalesce(json_extract(j.data,'$.source'),'') FROM jobs j JOIN ancestors a ON j.id=a.source
      WHERE json_extract(j.data,'$.mode')='mission'
    ),
    family(id) AS (
      SELECT id FROM ancestors WHERE source=''
      UNION
      SELECT j.id FROM jobs j JOIN family f ON json_extract(j.data,'$.source')=f.id
      WHERE json_extract(j.data,'$.mode')='mission'
    )
    SELECT coalesce(sum(json_extract(data,'$.cost')),0),coalesce(sum(json_extract(data,'$.held')),0),count(*),
        coalesce(sum(json_extract(data,'$.metadata.local_replays')),0),coalesce(sum(json_extract(data,'$.metadata.accept.local_count')),0)
    FROM jobs JOIN family USING(id)"#;
    let r = db
        .query_row(sql, [id], |row| {
            Ok(Totals {
                spent: row.get(0)?,
                held: row.get(1)?,
                launches: row.get(2)?,
                replays: row.get(3)?,
                followups: row.get(4)?,
            })
        })
        .map_err(err)?;
    if r.launches == 0 {
        return Err("Не найдена исходная миссия / Missing mission root".into());
    }
    Ok(r)
}

#[tauri::command]
pub fn mission_cost(state: State<'_, Engine>, id: String) -> Res<Totals> {
    totals(&state, &id)
}

pub fn ceiling(global: u64, used: u64, limit: Option<u64>, totals: &Totals) -> Res<u64> {
    if totals.held > 0 {
        return Err(
            "Сверьте расходы в истории продолжений / Unresolved charge in mission history".into(),
        );
    }
    let available = limit.unwrap_or(global).saturating_sub(totals.spent);
    Ok(global.min(used.saturating_add(available)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn budgets_include_siblings_and_exclude_workers_and_unrelated_runs() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("db");
        let e = Engine::open(db.clone()).unwrap();
        for (id, source, cost, mode) in [
            ("root", "", 5, "mission"),
            ("a", "root", 4, "mission"),
            ("b", "root", 3, "mission"),
            ("c", "a", 2, "mission"),
            ("worker", "a", 0, "worker"),
            ("other", "", 110, "mission"),
        ] {
            e.save(
                &Job {
                    id: id.into(),
                    mode: mode.into(),
                    source: source.into(),
                    cost,
                    metadata:json!({"local_replays":if id=="a" || id=="b" || id=="other"{1}else{0}}),
                    ..Default::default()
                },
                true,
            )
            .unwrap();
        }
        drop(e);
        let e = Engine::open(db).unwrap();
        let t = totals(&e, "c").unwrap();
        assert_eq!(t.replays, 2);
        assert_eq!((t.launches, t.spent, t.held), (4, 14, 0));
        assert_eq!(ceiling(200, 124, Some(20), &t).unwrap(), 130);
        assert_eq!(ceiling(125, 124, Some(20), &t).unwrap(), 125);
        assert_eq!(ceiling(200, 124, Some(10), &t).unwrap(), 124);
        assert!(totals(&e, "worker").is_err());
        let mut b = e.get("b").unwrap();
        b.held = 1;
        e.save(&b, false).unwrap();
        assert!(ceiling(200, 125, Some(20), &totals(&e, "a").unwrap()).is_err());
        assert_eq!(totals(&e, "other").unwrap().spent, 110);
    }
}
