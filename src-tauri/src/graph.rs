//! Dependency IDs always refer to non-empty input lines, never to worker slots.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Edge {
    pub(crate) from: usize,
    pub(crate) to: usize,
    reason: String,
    via: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Graph {
    pub order: Vec<Vec<usize>>,
    pub edges: Vec<Edge>,
    pub critical: Vec<usize>,
}

pub fn parse(input: &[String]) -> Res<(Vec<String>, Vec<Edge>)> {
    let mut tasks = vec![];
    let mut edges = vec![];
    for (i, line) in input.iter().enumerate() {
        let to = i + 1;
        let Some(rest) = line.strip_prefix('[') else {
            tasks.push(line.clone());
            continue;
        };
        let invalid = || format!("Шаг #{to} · ожидается [1, 2] текст / Invalid dependencies");
        let (prefix, task) = rest.split_once(']').ok_or_else(invalid)?;
        if task.trim().is_empty() || task.trim_start().starts_with('[') {
            return Err(invalid());
        }
        let mut unique = BTreeSet::new();
        for token in prefix.split(',').map(str::trim) {
            let from = token.parse::<usize>().map_err(|_| invalid())?;
            if !token.bytes().all(|b| b.is_ascii_digit())
                || !(1..=input.len()).contains(&from)
                || from == to
                || !unique.insert(from)
            {
                return Err(format!(
                    "Шаг #{to} · неверная зависимость / Invalid dependency #{from}"
                ));
            }
            edges.push(Edge {
                from,
                to,
                reason: "manual".into(),
                via: String::new(),
            });
        }
        tasks.push(task.trim().to_owned());
    }
    topology(input.len(), &edges)?;
    Ok((tasks, edges))
}

fn topology(n: usize, edges: &[Edge]) -> Res<Vec<usize>> {
    let mut waiting = vec![BTreeSet::new(); n + 1];
    for e in edges {
        if !(1..=n).contains(&e.from) || !(1..=n).contains(&e.to) || !waiting[e.to].insert(e.from) {
            return Err("Invalid dependency graph".into());
        }
    }
    let mut left: BTreeSet<_> = (1..=n).collect();
    let mut out = vec![];
    while !left.is_empty() {
        let Some(id) = left
            .iter()
            .copied()
            .find(|&v| waiting[v].is_disjoint(&left))
        else {
            let mut cycle = vec![];
            let mut id = *left.first().unwrap();
            loop {
                if let Some(start) = cycle.iter().position(|&x| x == id) {
                    cycle.push(id);
                    let path = cycle[start..]
                        .iter()
                        .rev()
                        .map(|x| format!("#{x}"))
                        .collect::<Vec<_>>()
                        .join(" → ");
                    return Err(format!("Цикл зависимостей / Cycle · {path}"));
                }
                cycle.push(id);
                id = *waiting[id].intersection(&left).next().unwrap();
            }
        };
        out.push(id);
        left.remove(&id);
    }
    Ok(out)
}

fn schedule(n: usize, edges: Vec<Edge>, parallel: bool) -> Res<Graph> {
    let topo = topology(n, &edges)?;
    let mut longest = vec![vec![]; n + 1];
    for &id in topo.iter().rev() {
        let next = edges
            .iter()
            .filter(|e| e.from == id)
            .map(|e| e.to)
            .min_by_key(|&j| (std::cmp::Reverse(longest[j].len()), j));
        longest[id] = std::iter::once(id)
            .chain(next.into_iter().flat_map(|j| longest[j].iter().copied()))
            .collect();
    }
    let mut order = vec![];
    let mut left: BTreeSet<_> = topo.into_iter().collect();
    while !left.is_empty() {
        let blocked: BTreeSet<_> = edges
            .iter()
            .filter(|e| left.contains(&e.from))
            .map(|e| e.to)
            .collect();
        let mut ready: Vec<_> = left.difference(&blocked).copied().collect();
        ready.sort_by_key(|&id| std::cmp::Reverse(longest[id].len()));
        ready.truncate(if parallel { 2 } else { 1 });
        for id in &ready {
            left.remove(id);
        }
        order.push(ready);
    }
    let critical = longest[order[0][0]].clone();
    Ok(Graph {
        order,
        edges,
        critical,
    })
}

impl Graph {
    pub fn separate(&mut self, wave: usize, reason: &str, via: &str) -> Res<()> {
        let ids = self
            .order
            .get_mut(wave)
            .filter(|x| x.len() == 2)
            .ok_or("Missing pair")?;
        let to = ids.pop().unwrap();
        self.edges.push(Edge {
            from: ids[0],
            to,
            reason: reason.into(),
            via: via.into(),
        });
        self.order.insert(wave + 1, vec![to]);
        self.critical = schedule(
            self.order.iter().map(Vec::len).sum(),
            self.edges.clone(),
            false,
        )?
        .critical;
        Ok(())
    }
    pub fn plan(
        mut edges: Vec<Edge>,
        scopes: &[Vec<String>],
        map: &code_map::Map,
        parallel: bool,
    ) -> Res<Self> {
        // Respect explicit constraints first. Use one stable ordering for inferred
        // edges, even when two modules reference one another.
        let topo = topology(scopes.len(), &edges)?;
        let mut ancestors = vec![BTreeSet::new(); scopes.len() + 1];
        for (i, &to) in topo.iter().enumerate() {
            let mut prior = BTreeSet::new();
            for e in edges.iter().filter(|e| e.to == to) {
                prior.insert(e.from);
                prior.extend(&ancestors[e.from]);
            }
            for &from in topo[..i].iter().rev() {
                if prior.contains(&from) {
                    continue;
                }
                let a = &scopes[from - 1];
                let b = &scopes[to - 1];
                let (reason, via) = if a.is_empty() || b.is_empty() {
                    ("unknown", String::new())
                } else if let Some(path) = a.iter().find(|x| b.contains(x)) {
                    ("file", path.clone())
                } else if let Some(symbol) = a
                    .iter()
                    .find_map(|x| b.iter().find_map(|y| map.reference(x, y)))
                {
                    ("symbol", symbol.to_owned())
                } else {
                    continue;
                };
                edges.push(Edge {
                    from,
                    to,
                    reason: reason.into(),
                    via,
                });
                prior.insert(from);
                prior.extend(&ancestors[from]);
            }
            ancestors[to] = prior;
        }
        schedule(scopes.len(), edges, parallel)
    }
    pub fn validate(&self, input: &[String], parallel: bool, waves: Vec<Vec<String>>) -> Res<()> {
        let (tasks, manual) = parse(input)?;
        if !manual.iter().all(|e| self.edges.contains(e))
            || schedule(tasks.len(), self.edges.clone(), parallel)? != *self
            || self
                .order
                .iter()
                .map(|ids| {
                    ids.iter()
                        .map(|id| tasks[id - 1].clone())
                        .collect::<Vec<_>>()
                })
                .ne(waves)
        {
            return Err("Граф изменён / Recalculate graph".into());
        }
        Ok(())
    }
    pub fn needs_check(&self, cursor: usize, verified: usize) -> bool {
        let Some(next) = self.order.get(cursor) else {
            return false;
        };
        let pending: BTreeSet<_> = self
            .order
            .iter()
            .take(cursor)
            .skip(verified)
            .flatten()
            .copied()
            .collect();
        self.edges
            .iter()
            .any(|e| next.contains(&e.to) && pending.contains(&e.from))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lines(s: &str) -> Vec<String> {
        s.lines().map(String::from).collect()
    }
    #[test]
    fn rejects_bad_edges_and_identifies_cycle() {
        for s in [
            "[1] self",
            "[] empty",
            "[0] zero",
            "[2] unknown",
            "ok\n[1, 1] repeated",
            "ok\n[1] ",
            "[a] text",
            "[2 broken",
            "ok\n[1][1] two",
        ] {
            assert!(parse(&lines(s)).is_err(), "{s}");
        }
        let error = parse(&lines("[2] blocked\n[3] b\n[2] c")).unwrap_err();
        assert!(error.contains("#2") && error.contains("#3") && !error.contains("#1"));
    }
    #[test]
    fn prioritizes_long_chain_and_checks_joins() {
        let input = lines("a\nb\nc\n[3] d\n[2,4] e");
        let (_, edges) = parse(&input).unwrap();
        let g = schedule(5, edges, true).unwrap();
        assert_eq!(g.order, vec![vec![3, 2], vec![4, 1], vec![5]]);
        assert_eq!(g.critical, vec![3, 4, 5]);
        assert!(g.needs_check(1, 0));
        assert!(g.needs_check(2, 1));
        assert!(!g.needs_check(2, 2));
        assert!(!g.needs_check(3, 0));
        g.validate(&input, true, vec![lines("c\nb"), lines("d\na"), lines("e")])
            .unwrap();
        assert!(g.validate(&input, false, vec![]).is_err());
    }
    #[test]
    fn uncertain_scope_separates_both_sides_and_preserves_user_order() {
        let (_, edges) = parse(&lines("[2] a\nb\nunknown\nc\nd")).unwrap();
        let g = Graph::plan(
            edges,
            &[lines("a"), lines("a"), vec![], lines("c"), lines("d")],
            &Default::default(),
            true,
        )
        .unwrap();
        assert_eq!(g.order, vec![vec![2], vec![1], vec![3], vec![4, 5]]);
        assert_eq!(g.edges.len(), 4);
    }
}
