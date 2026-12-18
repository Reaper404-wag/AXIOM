//! Isolated CLI profiles. Only the provider's CLI reads its credentials.
//! Project grants pin a managed profile to the account that was approved.
use super::*;
#[path = "capacity.rs"]
pub mod capacity;
#[path = "measurements.rs"]
pub mod measurements;
#[derive(Default)]
pub struct Active {
    held: i64,
    overlap: bool,
}
use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;
use std::time::Duration;

pub fn init(db: &Connection) -> Res<()> {
    measurements::init(db)?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS profiles(id TEXT PRIMARY KEY, label TEXT UNIQUE, kind TEXT);
        CREATE TABLE IF NOT EXISTS profile_access(project TEXT, id TEXT, identity TEXT, PRIMARY KEY(project,id));
        CREATE TABLE IF NOT EXISTS quota_samples(id TEXT, role TEXT, used INTEGER);").map_err(err)
}
#[derive(Clone, Default, Serialize, Deserialize, Debug)]
pub struct Window {
    left: i64,
    minutes: Option<i64>,
    reset: Option<u64>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Meter {
    pub plan: String,
    windows: Vec<Window>,
    #[serde(skip)]
    pub identity: String,
    #[serde(skip)]
    pub expected: String,
    #[serde(skip)]
    pub extra: i64,
    #[serde(skip)]
    pub initial: Option<i64>,
    #[serde(skip)]
    observed: bool,
    #[serde(skip)]
    changed: bool,
    #[serde(skip)]
    forecast: i64,
    #[serde(skip)]
    fast: bool,
}
fn label(v: &Value) -> String {
    v.as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 40
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || " _-.".contains(c))
        })
        .unwrap_or("")
        .into()
}
fn identity(account: &Value) -> String {
    let Some(s) = account["email"].as_str().filter(|v| !v.trim().is_empty()) else {
        return String::new();
    };
    editor::digest(format!("axiom-profile:{}", s.trim().to_lowercase()))
}
fn window(win: &Value, claude: bool, duration: Option<i64>) -> Option<Window> {
    let used = win[if claude {
        "used_percentage"
    } else {
        "usedPercent"
    }]
    .as_f64()?;
    if !(0.0..=100.0).contains(&used) {
        return None;
    }
    let at = &win[if claude { "resets_at" } else { "resetsAt" }];
    let reset = if at.is_null() {
        None
    } else {
        Some(at.as_u64()?)
    };
    if reset.is_some_and(|s| s <= now() / 1000) {
        return None;
    }
    Some(Window {
        left: 100 - used.ceil() as i64,
        minutes: duration.or_else(|| win["windowDurationMins"].as_i64()),
        reset,
    })
}
impl Meter {
    pub fn prepare_default(&mut self, e: &Engine, path: &str, kind: &str) -> Res<()> {
        if self.fast {
            let base = capacity::rate(e, "default", kind)?;
            let adjusted = measurements::adjust(e, path, "default", &self.identity, kind, base)?;
            self.forecast = adjusted.typical;
        }
        Ok(())
    }
    pub fn account(&mut self, account: &Value) -> Res<()> {
        self.identity = identity(account);
        if !self.expected.is_empty() && self.identity != self.expected {
            return Err("Вход в профиль изменился / Account changed".into());
        }
        self.plan = label(&account["planType"]);
        Ok(())
    }
    pub(super) fn begin_turn(&mut self) {
        self.observed = false;
        self.initial = self.left();
    }
    pub fn update(&mut self, data: &Value, initial: bool) -> Option<i64> {
        let limits = if data["rateLimitsByLimitId"]["codex"].is_object() {
            &data["rateLimitsByLimitId"]["codex"]
        } else {
            &data["rateLimits"]
        };
        if !initial && limits["limitId"].as_str().is_some_and(|s| s != "codex") {
            return self.left();
        }
        let plan = label(&limits["planType"]);
        if !plan.is_empty() {
            self.plan = plan;
        }
        let mut found = vec![];
        for name in ["primary", "secondary"] {
            let w = &limits[name];
            if w.is_null() {
                continue;
            }
            let Some(win) = window(w, false, None) else {
                self.changed = true;
                self.windows.clear();
                return None;
            };
            found.push(win);
        }
        if initial {
            self.changed = false;
            self.observed = false;
        } else if self.initial.is_some()
            && (self.windows.len() != found.len()
                || self
                    .windows
                    .iter()
                    .zip(&found)
                    .any(|(a, b)| a.reset != b.reset || a.minutes != b.minutes || b.left > a.left))
        {
            self.changed = true;
        }
        // Never allow a partial notification to raise the remaining quota.
        if !initial && found.len() < self.windows.len() && !found.is_empty() {
            if let Some(old) = self.windows.iter().min_by_key(|v| v.left) {
                found.push(old.clone());
            }
        }
        self.windows = found;
        let left = self.left();
        if initial {
            self.initial = left;
        } else {
            self.observed = left.is_some();
        }
        left
    }
    fn left(&self) -> Option<i64> {
        self.windows.iter().map(|w| w.left).min()
    }
    pub fn permits(&self, reserve: u8) -> bool {
        self.left()
            .is_some_and(|n| n > i64::from(reserve) + self.extra)
    }
}
#[derive(Clone)]
struct Profile {
    id: String,
    name: String,
    kind: String,
    pin: String,
    enabled: bool,
}
pub fn codex_allowed(e: &Engine, path: &str) -> Res<bool> {
    Ok(list(e, path)?
        .iter()
        .any(|p| p.enabled && p.kind == "codex"))
}
fn list(e: &Engine, path: &str) -> Res<Vec<Profile>> {
    let db = e.db.lock().unwrap();
    let mut q=db.prepare("SELECT p.id,p.label,p.kind,a.identity FROM
        (SELECT 'default' AS id,'Codex' AS label,'codex' AS kind UNION ALL SELECT id,label,kind FROM profiles) p
        LEFT JOIN profile_access a ON a.id=p.id AND a.project=? ORDER BY p.id").map_err(err)?;
    let rows = q
        .query_map([path], |r| {
            let id: String = r.get(0)?;
            let pin: Option<String> = r.get(3)?;
            let enabled = pin.as_deref().map_or(id == "default", |s| !s.is_empty());
            Ok(Profile {
                id,
                name: r.get(1)?,
                kind: r.get(2)?,
                pin: pin.unwrap_or_default(),
                enabled,
            })
        })
        .map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}
fn dir(home: &Path, id: &str) -> PathBuf {
    home.join("profiles").join(id)
}
fn command(home: &Path, p: &Profile) -> Res<Command> {
    let cli = if p.kind == "codex" {
        providers::executable()
    } else {
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .filter(|p| p.is_absolute())
            .map(|p| p.join("claude.exe"))
            .find(|p| p.is_file())
    }
    .ok_or("CLI missing")?;
    let mut cmd = Command::new(cli);
    for key in [
        "OPENAI_API_KEY",
        "CODEX_API_KEY",
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
        "CLAUDE_CODE_OAUTH_TOKEN",
        "CLAUDE_CODE_USE_BEDROCK",
        "CLAUDE_CODE_USE_VERTEX",
        "CLAUDE_CODE_USE_FOUNDRY",
    ] {
        cmd.env_remove(key);
    }
    if p.id != "default" {
        let path = dir(home, &p.id);
        if !path.is_dir() {
            return Err("Profile directory missing".into());
        }
        cmd.env(
            if p.kind == "codex" {
                "CODEX_HOME"
            } else {
                "CLAUDE_CONFIG_DIR"
            },
            path,
        );
    }
    Ok(cmd)
}
pub(super) fn server(home: &Path, id: &str) -> Res<Command> {
    #[cfg(test)]
    {
        let _ = home;
        let mut cmd = Command::new("python");
        cmd.args([
            "-I",
            "-u",
            "tests/fake.py",
            if id == "default" { "low" } else { "backup" },
        ]);
        Ok(cmd)
    }
    #[cfg(not(test))]
    {
        let mut cmd = command(
            home,
            &Profile {
                id: id.into(),
                kind: "codex".into(),
                name: String::new(),
                pin: String::new(),
                enabled: false,
            },
        )?;
        cmd.args(["app-server", "--listen", "stdio://"]);
        Ok(cmd)
    }
}
async fn probe(home: &Path, p: &Profile) -> Res<Meter> {
    if p.kind == "claude" {
        return claude_status(home, p).await;
    }
    let mut j = Job {
        mode: "quota".into(),
        ..Default::default()
    };
    let (_tx, mut rx) = watch::channel(false);
    providers::protocol(
        None,
        server(home, &p.id)?,
        &mut j,
        home,
        String::new(),
        &mut rx,
        |_| Ok(()),
    )
    .await?;
    Ok(j.meter)
}
async fn inspect(home: &Path, items: &[Profile]) -> BTreeMap<String, Meter> {
    let mut work = tokio::task::JoinSet::new();
    for p in items.iter().cloned() {
        let home = home.to_owned();
        work.spawn(async move {
            let meter = tokio::time::timeout(Duration::from_secs(14), probe(&home, &p))
                .await
                .ok()?
                .ok()?;
            Some((p.id, meter))
        });
    }
    let mut result = BTreeMap::new();
    while let Some(row) = work.join_next().await {
        if let Ok(Some((id, m))) = row {
            result.insert(id, m);
        }
    }
    result
}
pub(super) fn role(j: &Job) -> &'static str {
    if matches!(j.mode.as_str(), "ask" | "plan") {
        "read"
    } else {
        capacity::kind(&j.task)
    }
}
fn margin(e: &Engine, id: &str, role: &str) -> Res<i64> {
    Ok(capacity::rate(e, id, role)?.guard)
}
fn eligible(e: &Engine, path: &str) -> Res<Vec<Profile>> {
    Ok(list(e, path)?
        .into_iter()
        .filter(|p| p.enabled && p.kind == "codex")
        .collect())
}
pub(super) struct Slot<'a> {
    e: &'a Engine,
    key: String,
    reserved: i64,
    pub id: String,
}
impl Drop for Slot<'_> {
    fn drop(&mut self) {
        let mut active = self.e.slots.lock().unwrap();
        if let Some(v) = active.get_mut(&self.key) {
            v.held -= self.reserved;
            if v.held <= 0 {
                active.remove(&self.key);
            }
        }
    }
}
impl Slot<'_> {
    pub fn finish(&self, j: &Job, completed: bool) {
        // A telemetry write failure must never replay a paid turn.
        let _ = measurements::save(self, j, completed);
    }
}
pub(super) async fn select<'a>(
    e: &'a Engine,
    j: &mut Job,
    stop: &mut watch::Receiver<bool>,
) -> Res<Slot<'a>> {
    let profiles = eligible(e, &j.project)?;
    let single = profiles.len() == 1 && profiles[0].id == "default" && profiles[0].pin.is_empty();
    let readings = if single {
        BTreeMap::new()
    } else {
        tokio::select! {q=inspect(&e.home,&profiles)=>q,_=stop.changed()=>return Err("Stopped".into())}
    };
    if *stop.borrow() {
        return Err("Stopped".into());
    }
    let mut active = e.slots.lock().unwrap();
    let mut accounts = capacity::pool(e, &j.project, profiles, &readings, single, &active)?;
    let index=capacity::choose(&accounts,j.reserve,role(j),j.next_kind)
      .ok_or("Недостаточно квоты Codex. Проверьте прогноз и разрешения профилей / No eligible Codex profile with quota headroom")?;
    let account = accounts.swap_remove(index);
    let rate = account.price(role(j));
    let pad = rate.guard;
    let extra = pad + account.held;
    let key = account.key;
    let p = account.profile;
    let usage = active.entry(key.clone()).or_default();
    usage.overlap |= usage.held > 0;
    usage.held += pad;
    j.profile = p.name;
    j.meter = Meter {
        fast: single,
        forecast: rate.typical,
        expected: if single { String::new() } else { key.clone() },
        extra,
        ..Default::default()
    };
    Ok(Slot {
        e,
        key,
        reserved: pad,
        id: p.id,
    })
}

fn claude_windows(v: &Value) -> Vec<Window> {
    let mut windows = vec![];
    for (name, minutes) in [("five_hour", 300), ("seven_day", 10080)] {
        let w = &v["rate_limits"][name];
        if w.is_null() {
            continue;
        }
        let Some(win) = window(w, true, Some(minutes)) else {
            return vec![];
        };
        if win.reset.is_none() {
            return vec![];
        }
        windows.push(win)
    }
    windows
}
async fn claude_status(home: &Path, p: &Profile) -> Res<Meter> {
    let mut cmd = command(home, p)?;
    ws::hide(&mut cmd);
    let output = tokio::process::Command::from(cmd)
        .current_dir(home)
        .args(["auth", "status", "--json"])
        .kill_on_drop(true)
        .output()
        .await
        .map_err(err)?;
    if !output.status.success() {
        return Err("Claude login required".into());
    }
    let v: Value = serde_json::from_slice(&output.stdout).map_err(err)?;
    if v["loggedIn"] != true || v["authMethod"] != "claude.ai" {
        return Err("Claude subscription unavailable".into());
    }
    let mut meter = Meter {
        plan: label(&v["subscriptionType"]),
        identity: identity(&v),
        ..Default::default()
    };
    let raw = fs::read_to_string(dir(home, &p.id).join("usage.json")).unwrap_or_default();
    if let Ok(snapshot) = serde_json::from_str::<Value>(&raw) {
        if !meter.identity.is_empty()
            && snapshot["identity"] == meter.identity
            && snapshot["at"]
                .as_u64()
                .is_some_and(|t| now().checked_sub(t).is_some_and(|age| age <= 300000))
        {
            let rows: Vec<Window> =
                serde_json::from_value(snapshot["windows"].clone()).unwrap_or_default();
            if rows
                .iter()
                .all(|w| (0..=100).contains(&w.left) && w.reset.is_some_and(|t| t > now() / 1000))
            {
                meter.windows = rows;
            }
        }
    }
    Ok(meter)
}
// Terminal helper for interactive login and Claude Code statusLine.
// Neither tokens nor raw status-line input are persisted.
pub fn terminal(home: &Path, args: &[String]) -> Res<()> {
    use std::io::Read;
    let [id, action] = args else {
        return Err("profile ID login|logout|open".into());
    };
    if id.len() != 24 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid profile".into());
    }
    let path = dir(home, id);
    if action == "status" {
        let mut raw = Vec::new();
        std::io::stdin()
            .take(524288)
            .read_to_end(&mut raw)
            .map_err(err)?;
        let data: Value = serde_json::from_slice(&raw).map_err(err)?;
        let windows = claude_windows(&data);
        let tag = std::env::var("AXIOM_CLAUDE_ACCOUNT").unwrap_or_default();
        if tag.len() != 64 || !tag.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("No profile session".into());
        }
        fs::write(
            path.join("usage.json"),
            json!({"at":now(),"identity":tag,"windows":windows}).to_string(),
        )
        .map_err(err)?;
        if let Some(n) = windows.iter().map(|w| w.left).min() {
            println!("AXIOM · {n}%")
        } else {
            println!("AXIOM · —")
        }
        return Ok(());
    }
    let db = Connection::open_with_flags(
        home.join("axiom.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .map_err(err)?;
    let kind = db
        .query_row("SELECT kind FROM profiles WHERE id=?", [id], |r| {
            r.get::<_, String>(0)
        })
        .map_err(err)?;
    let p = Profile {
        id: id.clone(),
        kind,
        name: String::new(),
        pin: String::new(),
        enabled: false,
    };
    let mut cmd = command(home, &p)?;
    match action.as_str() {
        "login" | "logout" => {
            cmd.current_dir(home);
            if p.kind == "codex" {
                cmd.arg(action);
            } else {
                cmd.args(["auth", action]);
            }
        }
        "open" if p.kind == "claude" => {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(err)?;
            let m = runtime.block_on(claude_status(home, &p))?;
            if m.identity.is_empty() {
                return Err("Account unknown".into());
            }
            let exe = std::env::current_exe()
                .map_err(err)?
                .to_string_lossy()
                .replace('\\', "/");
            if exe.contains(['\'', '"', '$', '\x60', '%', '!', '\n', '\r']) {
                return Err("Unsupported CLI path".into());
            }
            let status = format!("\"{exe}\" profile {id} status");
            let settings = json!({"statusLine":{"type":"command","command":status}});
            cmd.env("AXIOM_CLAUDE_ACCOUNT", m.identity)
                .arg("--settings")
                .arg(settings.to_string());
        }
        _ => return Err("Unknown profile action".into()),
    }
    if cmd.status().map_err(err)?.success() {
        Ok(())
    } else {
        Err("CLI exited".into())
    }
}
fn terminal_line(id: &str, action: &str) -> String {
    let exe = std::env::current_exe()
        .unwrap_or_default()
        .with_file_name("axiom-cli.exe");
    format!(
        "& '{}' profile {id} {action}",
        exe.to_string_lossy().replace('\'', "''")
    )
}
async fn manage(
    e: &Engine,
    project: &str,
    op: &str,
    id: &str,
    name: &str,
    kind: &str,
    reserve: u8,
) -> Res<Value> {
    if !project.is_empty() {
        e.memory(project)?;
    }
    if !(5..=95).contains(&reserve) {
        return Err("Invalid reserve".into());
    }
    let entries = list(e, project)?;
    let get = || entries.iter().find(|p| p.id == id).ok_or("Unknown profile");
    match op {
        "add" => {
            let name = name.trim();
            if !matches!(kind, "claude" | "codex")
                || name.is_empty()
                || name.chars().count() > 36
                || name
                    .chars()
                    .any(|c| !(c.is_alphanumeric() || " ._-".contains(c)))
                || entries.len() >= 9
                || entries
                    .iter()
                    .any(|p| p.name.to_lowercase() == name.to_lowercase())
            {
                return Err("Укажите уникальную метку без адреса почты. До 8 профилей / Use a unique alias, up to 8 profiles".into());
            }
            let id = editor::digest(format!("{kind}:{name}:{}", now()))[..24].to_string();
            fs::create_dir_all(e.home.join("profiles")).map_err(err)?;
            fs::create_dir(dir(&e.home, &id)).map_err(err)?;
            e.db.lock()
                .unwrap()
                .execute(
                    "INSERT INTO profiles VALUES(?,?,?)",
                    params![id, name, kind],
                )
                .map_err(err)?;
        }
        "enable" | "disable" if !project.is_empty() => {
            let p = get()?;
            if p.kind != "codex" {
                return Err("Not a Codex profile".into());
            }
            let pin = if op == "enable" {
                let meter = tokio::time::timeout(Duration::from_secs(14), probe(&e.home, p))
                    .await
                    .map_err(|_| "CLI timeout")?
                    .map_err(|_| "Войдите в Codex / Login required")?;
                if meter.identity.is_empty() || meter.left().is_none() {
                    return Err("Нет данных квоты или аккаунта / Unknown quota or account".into());
                }
                if entries
                    .iter()
                    .any(|q| q.id != p.id && q.pin == meter.identity)
                {
                    return Err("Повтор аккаунта / Duplicate account".into());
                }
                meter.identity
            } else {
                String::new()
            };
            e.db.lock()
                .unwrap()
                .execute(
                    "INSERT OR REPLACE INTO profile_access VALUES(?,?,?)",
                    params![project, id, pin],
                )
                .map_err(err)?;
        }
        "remove" if id != "default" => {
            get()?;
            let mut db = e.db.lock().unwrap();
            let tx = db.transaction().map_err(err)?;
            for table in [
                "profiles",
                "profile_access",
                "quota_samples",
                "quota_feedback",
            ] {
                tx.execute(&format!("DELETE FROM {table} WHERE id=?"), [id])
                    .map_err(err)?;
            }
            tx.commit().map_err(err)?;
        }
        "list" | "refresh" => {}
        _ => return Err("Invalid profile action".into()),
    }
    let entries = list(e, project)?;
    let readings = if op == "refresh" || op == "enable" || op == "disable" {
        inspect(&e.home, &entries).await
    } else {
        BTreeMap::new()
    };
    let mut out = vec![];
    let mut seen = BTreeSet::new();
    for p in entries {
        let m = readings.get(&p.id);
        let pad = margin(e, &p.id, "edit")?;
        let status = match m {
            None if matches!(op, "list" | "add" | "remove") => "idle",
            None => "offline",
            Some(m) if !p.pin.is_empty() && p.pin != m.identity => "changed",
            Some(m) if p.enabled && !m.identity.is_empty() && !seen.insert(m.identity.clone()) => {
                "duplicate"
            }
            Some(m) if m.left().is_none() => "unknown",
            Some(_) if p.kind == "claude" => "monitor",
            Some(m) if m.left().unwrap() <= i64::from(reserve) + pad => "low",
            _ => "ready",
        };
        out.push(json!({"id":p.id,"name":p.name,"kind":p.kind,"enabled":p.enabled,"status":status,"meter":m,"margin":pad,
        "login":if p.id=="default"{String::from("codex login")}else{terminal_line(&p.id,"login")},"logout":terminal_line(&p.id,"logout"),"open":terminal_line(&p.id,"open")}));
    }
    Ok(json!(out))
}
#[tauri::command]
pub async fn profiles(
    state: State<'_, Engine>,
    project: String,
    op: String,
    id: String,
    name: String,
    kind: String,
    reserve: u8,
) -> Res<Value> {
    let _guard = state.road_lock.try_lock().map_err(|_| "Busy")?;
    let (_lease, _rx) = state.acquire("profile-settings")?;
    let result = manage(&state, &project, &op, &id, &name, &kind, reserve).await;
    if op != "list" {
        state.trace(TestEvent::ProfileCheck, result.as_ref().err());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tightest_window_and_unknowns() {
        let mut m = Meter {
            extra: 5,
            ..Default::default()
        };
        let limits = json!({"rateLimits":{"primary":{"usedPercent":0}},"rateLimitsByLimitId":{"codex":{"planType":"plus","primary":{"usedPercent":2},"secondary":{"usedPercent":74.1}}}});
        assert_eq!(m.update(&limits, true), Some(25));
        assert_eq!(m.plan, "plus");
        assert!(!m.permits(20));
        assert!(m.permits(19));
        assert_eq!(
            m.update(&json!({"rateLimits":{"primary":{"usedPercent":4}}}), false),
            Some(25)
        );
        assert_eq!(
            m.update(
                &json!({"rateLimits":{"limitId":"other","primary":{"usedPercent":100}}}),
                false
            ),
            Some(25)
        );
        for bad in [
            json!({"usedPercent":-1}),
            json!({"usedPercent":0,"resetsAt":1}),
            json!({}),
            json!({"usedPercent":101}),
        ] {
            assert_eq!(
                m.update(
                    &json!({"rateLimits":{"primary":{"usedPercent":1},"secondary":bad}}),
                    true
                ),
                None
            );
            assert!(!m.permits(5));
        }
    }
    #[test]
    fn account_pin_and_claude_windows() {
        let a = json!({"email":"A@example.invalid","planType":"plus"});
        let mut m = Meter {
            expected: identity(&a),
            ..Default::default()
        };
        m.account(&a).unwrap();
        let s = serde_json::to_string(&m).unwrap();
        assert!(!s.contains("example") && !s.contains(&m.expected));
        assert!(m.account(&json!({"email":"b@example.invalid"})).is_err());
        assert!(m.account(&json!({})).is_err());
        let future = now() / 1000 + 120;
        let mut v = json!({"rate_limits":{"five_hour":{"used_percentage":12.3,"resets_at":future},"seven_day":{"used_percentage":81,"resets_at":future}}});
        let win = claude_windows(&v);
        assert_eq!((win[0].left, win[1].left), (87, 19));
        v["rate_limits"]["seven_day"]["resets_at"] = json!(1);
        assert!(claude_windows(&v).is_empty());
        assert!(claude_windows(&json!({})).is_empty());
    }
    #[tokio::test]
    async fn project_grants_route_calls_and_learn() {
        let d = tempfile::tempdir().unwrap();
        let e = Engine::open(d.path().join("db")).unwrap();
        let path = e.register(d.path()).unwrap();
        let other = e.register(&d.path().join("another")).unwrap();
        manage(&e, &path, "add", "", "Spare", "codex", 20)
            .await
            .unwrap();
        let id = list(&e, &path)
            .unwrap()
            .into_iter()
            .find(|p| p.id != "default")
            .unwrap()
            .id;
        let rows = manage(&e, &path, "enable", &id, "", "", 20).await.unwrap();
        assert!(!rows.to_string().contains("example.invalid"));
        assert!(!list(&e, &other)
            .unwrap()
            .iter()
            .any(|p| p.id == id && p.enabled));
        let (_tx, mut stop) = watch::channel(false);
        let mut j = Job {
            project: path.clone(),
            mode: "plan".into(),
            reserve: 20,
            ..Default::default()
        };
        let slot = select(&e, &mut j, &mut stop).await.unwrap();
        assert_eq!(slot.id, id);
        let preview = capacity::project(
            &e,
            &path,
            20,
            &[capacity::Step {
                batch: 1,
                phase: 1,
                step: 1,
                model: "Codex".into(),
                kind: "read",
                api: 0,
                expected: 0,
            }],
            0,
        )
        .await
        .unwrap();
        assert_eq!(preview["rows"][0]["name"], j.profile);
        assert_eq!(preview["rows"][0]["left"], 86);
        assert!(!preview.to_string().contains("example.invalid"));
        assert_eq!(j.profile, "Spare");
        assert_eq!(j.meter.extra, 3);
        let second = select(&e, &mut j, &mut stop).await.unwrap();
        assert_eq!(j.meter.extra, 6);
        drop(second);
        j.id = "sample".into();
        j.response_id = "T".into();
        j.remaining = Some(70);
        j.meter.initial = Some(90);
        j.meter.identity = "fixture".into();
        j.meter.observed = true;
        slot.finish(&j, true);
        drop(slot);
        assert_eq!(margin(&e, &id, "read").unwrap(), 3);
        assert_eq!(
            measurements::report(&e.db.lock().unwrap(), &path).unwrap()["excluded"]["overlap"],
            1
        );
        let fresh = select(&e, &mut j, &mut stop).await.unwrap();
        j.id = "new".into();
        j.meter.initial = Some(90);
        j.meter.identity = "fixture".into();
        j.meter.observed = true;
        fresh.finish(&j, true);
        drop(fresh);
        assert!(e.slots.lock().unwrap().is_empty());
        assert_eq!(margin(&e, &id, "read").unwrap(), 22);
        assert_eq!(margin(&e, &id, "edit").unwrap(), 5);
        providers::codex(&e, &mut j, d.path(), "test".into(), &mut stop, |_| Ok(()))
            .await
            .unwrap();
        assert_eq!(j.profile, "Spare");
        j.reserve = 70;
        assert!(select(&e, &mut j, &mut stop).await.is_err());
        for key in ["default", id.as_str()] {
            manage(&e, &path, "disable", key, "", "", 20).await.unwrap();
        }
        assert!(!codex_allowed(&e, &path).unwrap());
        assert!(codex_allowed(&e, &other).unwrap());
        assert!(select(&e, &mut j, &mut stop).await.is_err());
        manage(&e, &path, "remove", &id, "", "", 20).await.unwrap();
        assert!(dir(&e.home, &id).is_dir());
    }
}
