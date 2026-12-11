use super::*;
use portable_pty::{CommandBuilder, MasterPty, PtySize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use tauri::ipc::Channel;

pub fn digest(b: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(b))
}

fn target(dir: &Path, name: &str) -> Res<PathBuf> {
    if name.is_empty()
        || name.contains([':', '\0'])
        || name.contains("..")
        || name.starts_with(['/', '\\'])
        || ws::sensitive(name)
    {
        return Err("Invalid path".into());
    }
    let root = dir.canonicalize().map_err(err)?;
    let file = root.join(name);
    let parent = file
        .parent()
        .ok_or("Invalid path")?
        .canonicalize()
        .map_err(err)?;
    if !parent.starts_with(&root)
        || ws::sensitive(&parent.strip_prefix(&root).unwrap().to_string_lossy())
    {
        return Err("Outside workspace".into());
    }
    if let Ok(m) = file.symlink_metadata() {
        if !m.is_file() || m.file_type().is_symlink() {
            return Err("Regular files only".into());
        }
    }
    Ok(file)
}

pub(super) fn replace(dir: &Path, name: &str, old: Option<&str>, text: &str) -> Res<()> {
    if text.len() > 300000 || text.contains('\0') {
        return Err("Text limit: 300 KB".into());
    }
    let path = target(dir, name)?;
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap()).map_err(err)?;
    tmp.write_all(text.as_bytes()).map_err(err)?;
    tmp.as_file().sync_all().map_err(err)?;
    if let Some(expected) = old {
        let perms = path.metadata().map_err(err)?.permissions();
        if perms.readonly() || ws::read(dir, name)? != expected {
            return Err("Файл изменился на диске или защищён / File changed or read-only".into());
        }
        tmp.as_file().set_permissions(perms).map_err(err)?;
        tmp.persist(path).map_err(err)?;
    } else {
        tmp.persist_noclobber(path).map_err(err)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn save_file(
    state: State<'_, Engine>,
    path: String,
    name: String,
    old: Option<String>,
    text: String,
) -> Res<()> {
    state.memory(&path)?;
    let (_lease, _) = state.acquire("editor")?;
    let dir = Path::new(&path);
    if let Some(prev) = old.as_ref() {
        if ws::read(dir, &name)? != *prev {
            return Err("Конфликт версий / File changed".into());
        }
        let db = state.db.lock().unwrap();
        db.execute(
            "INSERT INTO versions(project,name,created,body) VALUES(?,?,?,?)",
            params![path, name, now(), prev],
        )
        .map_err(err)?;
        db.execute("DELETE FROM versions WHERE project=?1 AND name=?2 AND rowid NOT IN (SELECT rowid FROM versions WHERE project=?1 AND name=?2 ORDER BY rowid DESC LIMIT 20)",params![path,name]).map_err(err)?;
    }
    replace(dir, &name, old.as_deref(), &text)
}
#[tauri::command]
pub fn versions(state: State<'_, Engine>, path: String, name: String) -> Res<Vec<Value>> {
    let db = state.db.lock().unwrap();
    let mut q=db.prepare("SELECT created,body FROM versions WHERE project=? AND name=? ORDER BY rowid DESC LIMIT 20").map_err(err)?;
    let rows = q
        .query_map(params![path, name], |r| {
            Ok(json!({"at":r.get::<_,u64>(0)?,"text":r.get::<_,String>(1)?}))
        })
        .map_err(err)?;
    rows.collect::<Result<_, _>>().map_err(err)
}
#[tauri::command]
pub async fn git_info(state: State<'_, Engine>, path: String) -> Res<Value> {
    state.memory(&path)?;
    let dir = Path::new(&path);
    if !ws::root(dir) {
        return Err("Git root required".into());
    }
    let status = ws::git(dir, &["status", "--short", "--branch"])?;
    let log = ws::git(dir, &["log", "-18", "--format=%h  %s"])?;
    let diff = ws::git(
        dir,
        &["diff", "--no-ext-diff", "--no-textconv", "HEAD", "--stat"],
    )?;
    Ok(json!({"status":status,"log":log,"diff":diff}))
}
#[tauri::command]
pub async fn commit_file(
    state: State<'_, Engine>,
    path: String,
    name: String,
    text: String,
    message: String,
) -> Res<String> {
    state.memory(&path)?;
    let (_lease, _) = state.acquire("git")?;
    let dir = Path::new(&path);
    target(dir, &name)?;
    if !ws::root(dir)
        || message.trim().is_empty()
        || message.len() > 500
        || ws::read(dir, &name)? != text
    {
        return Err("Save the current file first".into());
    }
    if !ws::git(dir, &["diff", "--cached", "--name-only"])?.is_empty() {
        return Err("Индекс уже содержит изменения / Staged changes exist".into());
    }
    let spec = format!(":(literal){name}");
    ws::git(dir, &["add", "--", &spec])?;
    ws::git(dir, &["commit", "--only", "-m", &message, "--", &spec])
}
// Git may check a file out as CRLF after reversing an originally LF patch.
pub fn endings(dir: &Path, diff: &str) -> Vec<(String, String)> {
    let mut files = vec![];
    let mut header = false;
    for line in diff.lines() {
        if line.starts_with("diff --git ") {
            header = true
        }
        if line.starts_with("@@") {
            header = false
        }
        if !header {
            continue;
        }
        if let Some(name) = line.strip_prefix("--- a/") {
            let name = name.trim_end_matches('\t');
            if let Ok(body) = ws::read(dir, name) {
                if body.contains('\n') && !body.contains("\r\n") {
                    files.push((name.to_owned(), digest(body)));
                }
            }
        }
    }
    files
}
pub fn restore_endings(dir: &Path, files: &[(String, String)]) -> Res<()> {
    for (name, hash) in files {
        let text = ws::read(dir, name)?;
        if text.contains("\r\n") {
            let lf = text.replace("\r\n", "\n");
            if digest(&lf) == *hash {
                replace(dir, name, Some(&text), &lf)?;
            }
        }
    }
    Ok(())
}
pub fn fingerprint(dir: &Path, diff: &str) -> Res<String> {
    let mut hash = Sha256::new();
    let mut count = 0;
    // Git's patch headers use quoted paths for some control characters. Refuse ambiguous paths.
    for line in diff
        .lines()
        .filter(|l| l.starts_with("--- a/") || l.starts_with("+++ b/"))
    {
        let name = line[6..].trim_end_matches('\t');
        let p = target(dir, name)?;
        hash.update(name.as_bytes());
        hash.update([0]);
        if p.exists() {
            hash.update([1]);
            hash.update(fs::read(p).map_err(err)?);
        } else {
            hash.update([0]);
        }
        count += 1;
    }
    if count == 0
        || diff
            .lines()
            .any(|l| l.starts_with("--- \"") || l.starts_with("+++ \""))
    {
        return Err("Cannot fingerprint patch".into());
    }
    Ok(format!("{:x}", hash.finalize()))
}
#[tauri::command]
pub async fn undo(state: State<'_, Engine>, id: String) -> Res<()> {
    let (_lease, _) = state.acquire(&id)?;
    let mut j = state.get(&id)?;
    let dir = Path::new(&j.project);
    if j.stage != "applied"
        || j.checkpoint.is_empty()
        || ws::git(dir, &["rev-parse", "HEAD"])?.trim() != j.base
        || fingerprint(dir, &j.diff)? != j.checkpoint
        || !ws::git(dir, &["diff", "--cached", "--name-only"])?.is_empty()
    {
        return Err("Версия изменилась / Checkpoint mismatch".into());
    }
    j.stage = "applying".into();
    state.save(&j, false)?;
    let result = ws::write_patch(dir, &j.diff, true).and_then(|_| restore_endings(dir, &j.endings));
    j.stage = if result.is_ok() {
        "reverted"
    } else {
        "applied"
    }
    .into();
    state.save(&j, false)?;
    result
}

pub struct Terminal {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
    id: String,
}
impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.clamp(2, 250),
        cols: cols.clamp(10, 500),
        pixel_width: 0,
        pixel_height: 0,
    }
}
#[tauri::command]
pub fn term_open(
    state: State<'_, Engine>,
    id: String,
    path: String,
    cols: u16,
    rows: u16,
    output: Channel<Vec<u8>>,
) -> Res<()> {
    state.memory(&path)?;
    let pair = portable_pty::native_pty_system()
        .openpty(size(cols, rows))
        .map_err(err)?;
    let mut cmd = CommandBuilder::new(if cfg!(windows) {
        "powershell.exe"
    } else {
        "/bin/sh"
    });
    if cfg!(windows) {
        cmd.args(["-NoLogo", "-NoProfile"])
    }
    cmd.env("TERM", "xterm-256color");
    cmd.cwd(path);
    let writer = pair.master.take_writer().map_err(err)?;
    let mut reader = pair.master.try_clone_reader().map_err(err)?;
    let child = pair.slave.spawn_command(cmd).map_err(err)?;
    std::thread::spawn(move || {
        let mut buf = [0; 8192];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || output.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
        let _ = output.send(vec![]);
    });
    *state.terminal.lock().unwrap() = Some(Terminal {
        master: pair.master,
        writer,
        child,
        id,
    });
    Ok(())
}
#[tauri::command]
pub fn term_io(
    state: State<'_, Engine>,
    id: String,
    input: Option<String>,
    cols: Option<u16>,
    rows: Option<u16>,
    close: bool,
) -> Res<()> {
    let mut guard = state.terminal.lock().unwrap();
    let Some(t) = guard.as_mut().filter(|t| t.id == id) else {
        return Ok(());
    };
    if close {
        guard.take();
        return Ok(());
    }
    if let Some(data) = input {
        t.writer.write_all(data.as_bytes()).map_err(err)?
    }
    if let (Some(c), Some(r)) = (cols, rows) {
        t.master.resize(size(c, r)).map_err(err)?
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conflict() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        replace(p, "a.rs", None, "abc").unwrap();
        assert!(replace(p, "a.rs", Some("wrong"), "no").is_err());
        assert!(replace(p, "../b.rs", None, "no").is_err());
        assert!(replace(p, ".env", None, "no").is_err());
        replace(p, "a.rs", Some("abc"), "new").unwrap();
        assert_eq!(ws::read(p, "a.rs").unwrap(), "new")
    }
    #[test]
    fn undo_changes() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        ws::init(p, true).unwrap();
        let b = ws::clean(p).unwrap();
        let original = fs::read(p.join("price.js")).unwrap();
        let sibling = tempfile::tempdir().unwrap();
        let copy = sibling.path().join("worker");
        ws::prepare(p, &copy, &b).unwrap();
        ws::example(&copy).unwrap();
        let patch = ws::patch(&copy, &b).unwrap();
        let ends = endings(p, &patch);
        ws::apply(p, &b, &patch).unwrap();
        let f = fingerprint(p, &patch).unwrap();
        ws::write_patch(p, &patch, true).unwrap();
        restore_endings(p, &ends).unwrap();
        assert_eq!(fs::read(p.join("price.js")).unwrap(), original);
        assert_ne!(f, fingerprint(p, &patch).unwrap());
        assert_eq!(ws::clean(p).unwrap(), b);
    }
}

#[cfg(all(test, windows))]
#[test]
fn conpty_powershell_output() {
    let pair = portable_pty::native_pty_system()
        .openpty(size(80, 24))
        .unwrap();
    let mut reader = pair.master.try_clone_reader().unwrap();
    let mut writer = pair.master.take_writer().unwrap();
    let mut cmd = CommandBuilder::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NoLogo",
        "-NonInteractive",
        "-Command",
        "Write-Output 'AXIOM_PTY_OK'",
    ]);
    let mut child = pair.slave.spawn_command(cmd).unwrap();
    drop(pair.slave);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = [0; 1024];
        let mut data = Vec::new();
        let mut answered = false;
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 {
                break;
            }
            data.extend_from_slice(&buf[..n]);
            // ConPTY inherits the cursor and waits for this xterm response.
            if !answered && data.windows(4).any(|w| w == b"\x1b[6n") {
                writer.write_all(b"\x1b[1;1R").unwrap();
                writer.flush().unwrap();
                answered = true;
            }
            if String::from_utf8_lossy(&data).contains("AXIOM_PTY_OK") {
                let _ = tx.send(());
                break;
            }
        }
    });
    let outcome = rx.recv_timeout(std::time::Duration::from_secs(20));
    let _ = child.kill();
    let _ = child.wait();
    outcome.unwrap();
}
