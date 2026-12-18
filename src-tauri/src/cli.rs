use super::*;
use crossterm::{
    event::{self, KeyCode},
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    prelude::*,
    widgets::{Block, List, ListItem, Paragraph, Wrap},
};
use std::io::{self, Write};

fn rows(home: &Path) -> Res<Vec<Job>> {
    if !home.join("axiom.db").exists() {
        return Ok(vec![]);
    }
    let db = Connection::open_with_flags(
        home.join("axiom.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .map_err(err)?;
    let mut q = db
        .prepare("SELECT data FROM jobs ORDER BY created DESC LIMIT 300")
        .map_err(err)?;
    let mut out = vec![];
    for row in q.query_map([], |r| r.get::<_, String>(0)).map_err(err)? {
        out.push(serde_json::from_str(&row.map_err(err)?).map_err(err)?);
    }
    Ok(out)
}
fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect()
}

fn tui(home: &Path) -> Res<()> {
    struct Finish;
    impl Drop for Finish {
        fn drop(&mut self) {
            let _ = terminal::disable_raw_mode();
            let _ = execute!(io::stdout(), LeaveAlternateScreen);
        }
    }
    terminal::enable_raw_mode().map_err(err)?;
    let _guard = Finish;
    execute!(io::stdout(), EnterAlternateScreen).map_err(err)?;
    let mut term = Terminal::new(CrosstermBackend::new(io::stdout())).map_err(err)?;
    let mut selected = 0usize;
    let mut offset = 0u16;
    let mut data = rows(home)?;
    loop {
        selected = selected.min(data.len().saturating_sub(1));
        term.draw(|f| {
            let areas = Layout::horizontal([Constraint::Percentage(35), Constraint::Fill(1)])
                .split(f.area());
            let start = selected.saturating_sub(areas[0].height.saturating_sub(3) as usize);
            let items = data.iter().enumerate().skip(start).map(|(i, j)| {
                ListItem::new(format!(
                    " {} · {}",
                    j.stage,
                    plain(&j.task).lines().next().unwrap_or_default()
                ))
                .style(if i == selected {
                    Style::default().bg(Color::Magenta).fg(Color::Black)
                } else {
                    Style::default()
                })
            });
            f.render_widget(
                List::new(items).block(Block::bordered().title(" AXIOM / ↑ ↓ ")),
                areas[0],
            );
            let body = data
                .get(selected)
                .map(|j| {
                    plain(&format!(
                        "{} · {} · {} tokens\n{}\n\n{}\n\n{}\n{}\n{}\n{}",
                        j.id,
                        j.mode,
                        j.tokens,
                        j.project,
                        j.task,
                        j.answer,
                        j.error,
                        j.review,
                        j.diff
                    ))
                })
                .unwrap_or_else(|| "No sessions".into());
            f.render_widget(
                Paragraph::new(body)
                    .wrap(Wrap { trim: false })
                    .scroll((offset, 0))
                    .block(Block::bordered().title(" PgUp / PgDn   R refresh   Q quit ")),
                areas[1],
            );
        })
        .map_err(err)?;
        if let event::Event::Key(k) = event::read().map_err(err)? {
            if k.kind == event::KeyEventKind::Release {
                continue;
            }
            match k.code {
                KeyCode::Char('q') | KeyCode::Esc => break,
                KeyCode::Char('r') => data = rows(home)?,
                KeyCode::Up => {
                    selected = selected.saturating_sub(1);
                    offset = 0
                }
                KeyCode::Down => {
                    selected += 1;
                    offset = 0
                }
                KeyCode::PageUp => offset = offset.saturating_sub(10),
                KeyCode::PageDown => offset = offset.saturating_add(10),
                _ => {}
            }
        }
    }
    Ok(())
}

pub fn run() -> Res<()> {
    let home = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA required")?)
        .join("local.axiom.workbench");
    let args: Vec<_> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str).unwrap_or("--help");
    match command {
        "check-update" => return update::check_version(),
        "finish-update" => return update::finish(),
        "verify-release" => {
            return update::verify_release(Path::new(args.get(1).ok_or("Archive required")?))
        }
        "profile" => return subscriptions::terminal(&home, &args[1..]),
        "doctor" => {
            println!(
                "{}",
                json!({"version":env!("CARGO_PKG_VERSION"),"codex":providers::executable().is_some(),"git":std::process::Command::new("git").arg("--version").output().is_ok_and(|r| r.status.success())})
            );
            return Ok(());
        }
        "tui" => return tui(&home),
        "list" => {
            for j in rows(&home)? {
                println!(
                    "{}",
                    json!({"id":j.id,"task":j.task,"status":j.stage,"tokens":j.tokens,"project":j.project})
                );
            }
            return Ok(());
        }
        "show" | "accept" => {
            let id = args.get(1).ok_or("ID required")?;
            let j = rows(&home)?
                .into_iter()
                .find(|j| &j.id == id)
                .ok_or("Not found")?;
            if command == "accept" {
                println!(
                    "{}",
                    json!(mission::acceptance::local(&j.diff, &args[2..])?)
                );
            } else {
                println!("{}", json!(j));
            }
            return Ok(());
        }
        "mission" | "demo" | "index" | "search" | "route" | "graph" | "architecture"
        | "decompose" | "experience" => {}
        _ => {
            println!("AXIOM · {}\ndoctor | check-update | verify-release ZIP | profile ID login|logout|open | list | show ID | accept ID CRITERION... | tui | demo | index DIR | search DIR WORDS | experience DIR [QUERY] | route DIR TASK | graph DIR GOAL STEP... | architecture DIR [FILE] | decompose DIR LINE... | mission DIR TASK --run\nmission uses your Codex subscription in a trusted, clean Git repository. The CLI never applies a patch automatically.",env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
    }
    let e = Engine::open(home)?;
    let demo = command == "demo";
    let mut project = String::new();
    if !demo {
        let dir = PathBuf::from(args.get(1).ok_or("Directory required")?);
        if !dir.is_dir() {
            return Err("Not a directory".into());
        }
        project = e.register(&std::path::absolute(dir).map_err(err)?)?;
    }
    match command {
        "decompose" => println!(
            "{}",
            json!({"steps":breakdown::build(&e,&project,&args[2..].join("\n"),true)?})
        ),
        "architecture" => println!(
            "{}",
            code_map::inspect(&e, &project, args.get(2).map(String::as_str), true)?
        ),
        "route" | "graph" => {
            let spec = mission::Spec {
                project,
                task: args.get(2).ok_or("Task required")?.clone(),
                graph: command == "graph",
                steps: if command == "graph" {
                    args[3..].join("\n")
                } else {
                    String::new()
                },
                quality: "balanced".into(),
                budget: advisors::used(&e)?.saturating_add(500_000),
                run_limit: Some(500_000),
                parallel: true,
                cache: true,
                ..Default::default()
            };
            let pool = ["Codex", "Claude", "Gemini", "DeepSeek"].map(String::from);
            println!("{}", json!(router::propose(&e, &spec, &pool, "")?));
        }
        "experience" => println!("{}", memory::report(&e, &project, &args[2..].join(" "))?),
        "index" => println!("{}", context::refresh(&e, &project)?),
        "search" => println!(
            "{}",
            json!(context::search(&e, &project, &args[2..].join(" "))?)
        ),
        _ => {
            if !demo && (args.len() != 4 || args[3] != "--run") {
                return Err("Use mission DIR TASK --run".into());
            }
            let spec = mission::Spec {
                id: format!(
                    "{:036x}",
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap()
                        .as_nanos()
                ),
                project,
                demo,
                minutes: 20,
                reserve: 20,
                check: "git".into(),
                quality: "economy".into(),
                task: if demo { "Demo".into() } else { args[2].clone() },
                ..Default::default()
            };
            let rt = tokio::runtime::Runtime::new().map_err(err)?;
            let id = rt.block_on(async {
                let job = mission::begin(&e, spec, Default::default());
                tokio::pin!(job);
                tokio::select! {r=&mut job=>r,_=tokio::signal::ctrl_c()=>{
                if let Some((_,tx))=e.active.lock().unwrap().as_ref(){tx.send_replace(true);}
                job.await
                }}
            })?;
            let j = e.get(&id)?;
            writeln!(io::stdout(), "{}", json!(j)).map_err(err)?;
            if !matches!(j.stage.as_str(), "ready" | "reviewed") {
                return Err("Mission incomplete".into());
            }
        }
    }
    Ok(())
}
