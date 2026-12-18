//! Opt-in, bounded flight recorder. Never serialize a Job, exception, URL or IPC payload.
//! The on-disk journal survives a crash. Reparse into closed types before export.
use super::*;
use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::time::Instant;

const MAX: usize = 4096;
const FILE: &str = "test-session-v1.jsonl";

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    Start,
    Stop,
    Exit,
    UiError,
    UiRejection,
    Forecast,
    AutoPlan,
    Roadmap,
    Mission,
    Task,
    ProfileCheck,
    UpdateCheck,
    Job,
    QuotaCheck,
    ProjectOpen,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Failure {
    Quota,
    Auth,
    Timeout,
    Budget,
    Stopped,
    Tests,
    Git,
    Network,
    Policy,
    Busy,
    Other,
}
fn category(error: &str) -> Option<Failure> {
    if error.is_empty() {
        return None;
    }
    let s = error.chars().take(400).collect::<String>().to_lowercase();
    Some(
        [
            (
                Failure::Quota,
                &["quota", "rate limit", "квот", "резерв codex"][..],
            ),
            (
                Failure::Auth,
                &["login", "sign in", "войдите", "401", "403"],
            ),
            (Failure::Timeout, &["timeout", "deadline", "время вышло"]),
            (Failure::Budget, &["budget", "бюджет", "лимит api"]),
            (Failure::Stopped, &["stopped", "останов", "interrupted"]),
            (Failure::Tests, &["test", "suite", "проверк", "тест"]),
            (Failure::Git, &["git", "patch", "патч", "head "]),
            (Failure::Network, &["network", "connection", "http", "сеть"]),
            (
                Failure::Policy,
                &["policy", "sandbox", "permission", "доступ"],
            ),
            (Failure::Busy, &["busy", "уже идёт работа"]),
        ]
        .into_iter()
        .find(|(_, words)| words.iter().any(|w| s.contains(w)))
        .map_or(Failure::Other, |(f, _)| f),
    )
}

// All payload strings become finite enum variants. Even labels, paths,
// commit IDs and external model names must not pass through as-is.
macro_rules! codes {
 ($name:ident,$($variant:ident => $input:literal),+) => {
 #[derive(Clone,Copy,Debug,Serialize,Deserialize,PartialEq,Eq)]
 #[serde(rename_all="snake_case")]
 enum $name { $($variant,)+ Other }
 impl From<&str> for $name{
 fn from(s:&str)->Self{match s{$($input=>Self::$variant,)+ _=>Self::Other}}
 }
 }
}
codes!(Mode,Ask=>"ask",Plan=>"plan",Build=>"build",Mission=>"mission",Demo=>"demo",Team=>"team",Worker=>"worker",Council=>"council",Review=>"review");
codes!(Stage,Starting=>"starting",Working=>"working",Planning=>"planning",Reviewing=>"reviewing",Verifying=>"verifying",Integrating=>"integrating",Ready=>"ready",Done=>"done",Error=>"error",Paused=>"paused",Stopped=>"stopped",Interrupted=>"interrupted",Applying=>"applying",Applied=>"applied",Reverted=>"reverted",Reviewed=>"reviewed",Codex=>"codex",Unknown=>"unknown");
codes!(Model,Codex=>"Codex",Claude=>"Claude",Gemini=>"Gemini",Deepseek=>"DeepSeek",Ollama=>"Ollama");
#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Debug)]
struct Metrics {
    run: u32,
    parent: Option<u32>,
    mode: Mode,
    stage: Stage,
    model: Model,
    profile: Option<u32>,
    elapsed_ms: u64,
    tokens: u64,
    cached: u64,
    commands: u32,
    failed_commands: u32,
    changes: u32,
    patch: bool,
    verified: u64,
    check_failed: bool,
    remaining_decile: Option<u8>,
}
#[derive(Serialize, Deserialize, Debug)]
struct Row {
    ms: u64,
    event: Event,
    #[serde(skip_serializing_if = "Option::is_none")]
    failure: Option<Failure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    job: Option<Metrics>,
    #[serde(skip_serializing_if = "Option::is_none")]
    forecast: Option<[u64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<[u32; 3]>,
}
fn version() -> [u32; 3] {
    let mut v = env!("CARGO_PKG_VERSION")
        .split('.')
        .map(|s| s.parse().unwrap_or_default());
    std::array::from_fn(|_| v.next().unwrap_or_default())
}
#[derive(Default)]
pub struct Journal {
    began: Option<Instant>,
    count: usize,
    failed: bool,
    ids: BTreeMap<String, u32>,
    profiles: BTreeMap<String, u32>,
    last: BTreeMap<u32, (Metrics, Option<Failure>)>,
}
fn ordinal(map: &mut BTreeMap<String, u32>, key: &str) -> u32 {
    let next = map.len() as u32 + 1;
    *map.entry(key.to_string()).or_insert(next)
}
fn rows(home: &Path) -> Res<Vec<Row>> {
    use std::io::Read;
    let path = home.join(FILE);
    if !path.is_file() {
        return Ok(vec![]);
    }
    let file = fs::File::open(path).map_err(err)?;
    if file.metadata().map_err(err)?.len() > 4 * 1024 * 1024 {
        return Err("Invalid test log".into());
    }
    let mut out = vec![];
    for line in std::io::BufReader::new(file.take(4 * 1024 * 1024))
        .lines()
        .take(MAX)
    {
        let Ok(row) = serde_json::from_str::<Row>(&line.map_err(err)?) else {
            break;
        };
        out.push(row)
    }
    Ok(out)
}
impl Journal {
    pub fn load(home: &Path) -> Self {
        Self {
            count: rows(home).map_or(0, |r| r.len()),
            ..Default::default()
        }
    }
    fn start(&mut self, home: &Path) -> Res<()> {
        if self.began.is_some() {
            return Err("Already recording".into());
        }
        let mut f = tempfile::NamedTempFile::new_in(home).map_err(err)?;
        let row = Row {
            ms: 0,
            event: Event::Start,
            failure: None,
            job: None,
            forecast: None,
            version: Some(version()),
        };
        writeln!(f, "{}", json!(row)).map_err(err)?;
        f.as_file().sync_all().map_err(err)?;
        f.persist(home.join(FILE)).map_err(err)?;
        *self = Self {
            began: Some(Instant::now()),
            count: 1,
            ..Default::default()
        };
        Ok(())
    }
    fn push(
        &mut self,
        home: &Path,
        event: Event,
        failure: Option<Failure>,
        job: Option<Metrics>,
        forecast: Option<[u64; 3]>,
    ) {
        let Some(start) = self.began else { return };
        let row = Row {
            ms: start.elapsed().as_millis() as u64,
            event,
            failure,
            job,
            forecast,
            version: None,
        };
        let line = format!("{}\n", json!(row));
        if fs::OpenOptions::new()
            .append(true)
            .open(home.join(FILE))
            .and_then(|mut f| f.write_all(line.as_bytes()))
            .is_ok()
        {
            self.count += 1
        } else {
            self.failed = true;
        }
        if self.count >= MAX || self.failed || matches!(event, Event::Stop | Event::Exit) {
            self.began = None;
            self.ids.clear();
            self.profiles.clear();
            self.last.clear();
        }
    }
    pub fn job(&mut self, home: &Path, j: &Job) {
        if self.began.is_none() {
            return;
        }
        let run = ordinal(&mut self.ids, &j.id);
        let parent = (!j.source.is_empty()).then(|| ordinal(&mut self.ids, &j.source));
        let profile = (!j.profile.is_empty()).then(|| ordinal(&mut self.profiles, &j.profile));
        let job = Metrics {
            run,
            parent,
            profile,
            mode: j.mode.as_str().into(),
            stage: j.stage.as_str().into(),
            model: if profile.is_some() {
                Model::Codex
            } else {
                j.engine_model.as_str().into()
            },
            elapsed_ms: j.elapsed,
            tokens: j.tokens,
            cached: j.cached,
            commands: j.commands,
            failed_commands: j.failed,
            changes: j.changes,
            patch: !j.diff.is_empty(),
            verified: j.metadata["verified"].as_u64().unwrap_or_default(),
            check_failed: j.metadata["check_failed"] == true,
            remaining_decile: j
                .remaining
                .filter(|v| (0..=100).contains(v))
                .map(|n| (n / 10) as u8),
        };
        let failure = category(&j.error);
        if self
            .last
            .get(&run)
            .is_some_and(|(m, f)| m == &job && *f == failure)
        {
            return;
        }
        self.last.insert(run, (job.clone(), failure));
        self.push(home, Event::Job, failure, Some(job), None)
    }
    fn status(&self) -> Value {
        json!({"recording":self.began.is_some(),"count":self.count,"limit":MAX,"failed":self.failed})
    }
}
impl Engine {
    pub fn trace(&self, event: Event, error: Option<&String>) {
        let mut j = self.journal.lock().unwrap();
        if j.began.is_some() {
            j.push(
                &self.home,
                event,
                error.and_then(|s| category(s)),
                None,
                None,
            )
        }
    }
    pub fn trace_forecast(&self, result: &Res<Value>) {
        let mut j = self.journal.lock().unwrap();
        if j.began.is_some() {
            let counts = result
                .as_ref()
                .ok()
                .map(|q| ["total", "covered", "stress"].map(|k| q[k].as_u64().unwrap_or_default()));
            j.push(
                &self.home,
                Event::Forecast,
                result.as_ref().err().and_then(|s| category(s)),
                None,
                counts,
            )
        }
    }
}
fn report(home: &Path) -> Res<Value> {
    let rows = rows(home)?;
    if rows.first().is_none_or(|r| r.event != Event::Start) {
        return Err("No test session".into());
    }
    let latest = rows
        .iter()
        .filter_map(|row| row.job.as_ref().map(|j| (j.run, j)))
        .collect::<BTreeMap<_, _>>();
    let failures = rows.iter().filter(|row| row.failure.is_some()).count();
    Ok(
        json!({"format":"axiom-test/1","version":rows[0].version,"platform":std::env::consts::OS,"arch":std::env::consts::ARCH,
 "summary":{"records":rows.len(),"runs":latest.len(),"events_with_errors":failures,"duration_ms":rows.last().map(|v|v.ms),"closed":rows.last().is_some_and(|r|matches!(r.event,Event::Stop|Event::Exit)),"limit_reached":rows.len()==MAX},
 "forecast_columns":["total","covered","stress"],"events":rows}),
    )
}
#[tauri::command]
pub async fn test_session(state: State<'_, Engine>, op: String) -> Res<Value> {
    let e = &*state;
    if op == "export" {
        let result = {
            let _lock = e.journal.lock().unwrap();
            report(&e.home)?
        };
        let Some(dest) = rfd::AsyncFileDialog::new()
            .set_title("AXIOM · JSON")
            .add_filter("JSON", &["json"])
            .set_file_name("AXIOM-test.json")
            .save_file()
            .await
        else {
            return Ok(Value::Null);
        };
        let path = dest.path().with_extension("json");
        let mut out =
            tempfile::NamedTempFile::new_in(path.parent().ok_or("Invalid folder")?).map_err(err)?;
        out.write_all(&serde_json::to_vec_pretty(&result).map_err(err)?)
            .map_err(err)?;
        out.as_file().sync_all().map_err(err)?;
        out.persist_noclobber(path)
            .map_err(|_| "Выберите новое имя файла / Choose a new filename")?;
        return Ok(json!(true));
    }
    let mut j = e.journal.lock().unwrap();
    match op.as_str() {
        "start" if j.count == 0 => j.start(&e.home)?,
        "replace" => j.start(&e.home)?,
        "stop" => j.push(&e.home, Event::Stop, None, None, None),
        "clear" if j.began.is_none() => {
            if e.home.join(FILE).is_file() {
                fs::remove_file(e.home.join(FILE)).map_err(err)?
            }
            *j = Journal::default();
        }
        "status" => {}
        "ui_error" => j.push(&e.home, Event::UiError, None, None, None),
        "ui_rejection" => j.push(&e.home, Event::UiRejection, None, None, None),
        _ => return Err("Invalid test session action".into()),
    }
    Ok(j.status())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_recording_is_allowlisted_and_resumable() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("local");
        let e = Engine::open(home.clone()).unwrap();
        let secret = "private-code-and-user@example.invalid";
        let mut j = Job {
            id: secret.into(),
            project: secret.into(),
            mode: secret.into(),
            task: secret.into(),
            stage: secret.into(),
            metadata: json!({"verified":3,"private":secret,"spec":{"secret":secret}}),
            error: format!("quota {secret}"),
            source: format!("parent{secret}"),
            answer: secret.into(),
            engine_model: secret.into(),
            profile: secret.into(),
            diff: secret.into(),
            messages: vec![secret.into()],
            tokens: 1500,
            cached: 500,
            remaining: Some(38),
            ..Default::default()
        };
        e.save(&j, true).unwrap();
        assert!(!home.join(FILE).exists());
        e.journal.lock().unwrap().start(&home).unwrap();
        e.save(&j, false).unwrap();
        e.save(&j, false).unwrap();
        e.trace_forecast(&Ok(
            json!({"total":4,"covered":3,"stress":2,"profiles":[secret]}),
        ));
        j.stage = "done".into();
        j.error.clear();
        e.save(&j, false).unwrap();
        drop(e);
        assert!(!fs::read_to_string(home.join(FILE))
            .unwrap()
            .contains(secret));
        let e = Engine::open(home.clone()).unwrap();
        assert_eq!(e.journal.lock().unwrap().status()["recording"], false);
        let report = report(&home).unwrap();
        assert!(!report.to_string().contains(secret));
        assert_eq!(report["summary"]["records"], 4);
        assert_eq!(report["summary"]["closed"], false);
        assert_eq!(report["events"][1]["job"]["verified"], 3);
        assert_eq!(report["events"][1]["job"]["remaining_decile"], 3);
        assert_eq!(report["events"][1]["failure"], "quota");
        assert_eq!(report["events"][2]["forecast"], json!([4, 3, 2]));
        assert_eq!(report["events"][3]["job"]["stage"], "done");
    }
    #[test]
    fn no_raw_journal_data_can_reach_export() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        fs::write(home.join(FILE),"{\"ms\":0,\"event\":\"start\",\"name\":\"private\"}\n{\"event\":\"private\",\"ms\":1}\n{").unwrap();
        let result = report(home).unwrap();
        assert!(!result.to_string().contains("private"));
        assert_eq!(result["summary"]["records"], 1);
        let mut j = Journal::load(home);
        j.start(home).unwrap();
        j.count = MAX - 1;
        j.push(home, Event::UiError, None, None, None);
        assert!(j.began.is_none());
        j.start(home).unwrap();
        j.push(home, Event::Exit, None, None, None);
        j.push(home, Event::UiError, None, None, None);
        assert_eq!(report(home).unwrap()["summary"]["records"], 2);
        assert_eq!(report(home).unwrap()["summary"]["closed"], true);
    }
}
