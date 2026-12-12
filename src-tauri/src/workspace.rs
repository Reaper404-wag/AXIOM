use crate::{err, Res};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

pub fn hide(c: &mut Command) {
    #[cfg(windows)]
    c.creation_flags(0x08000000);
}

fn command(dir: &Path) -> Command {
    let mut c = Command::new("git");
    hide(&mut c);
    c.current_dir(dir).env("GIT_TERMINAL_PROMPT", "0").args([
        "-c",
        "core.hooksPath=NUL",
        "-c",
        "core.quotePath=false",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "color.ui=false",
    ]);
    c
}
fn decode(out: std::process::Output) -> Res<String> {
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr)
            .trim()
            .chars()
            .take(650)
            .collect());
    }
    String::from_utf8(out.stdout).map_err(|_| "UTF-8 required".into())
}
pub fn git(dir: &Path, args: &[&str]) -> Res<String> {
    decode(
        command(dir)
            .args(args)
            .output()
            .map_err(|e| format!("Git · {e}"))?,
    )
}
pub fn format_check(dir: &Path) -> Res<(bool, String)> {
    let out = command(dir)
        .args(["diff", "--check", "HEAD"])
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok((true, "git diff --check · OK".into()));
    }
    if out.stdout.is_empty() {
        return decode(out).map(|s| (false, s));
    }
    let details = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|s| !s.starts_with('+'))
        .take(30)
        .collect::<Vec<_>>()
        .join("\n");
    Ok((
        false,
        format!(
            "git diff --check · whitespace errors\n{}",
            details.chars().take(4000).collect::<String>()
        ),
    ))
}
pub fn ignored(dir: &Path, name: &str) -> Res<bool> {
    let out = command(dir)
        .args(["check-ignore", "--quiet", "--", name])
        .output()
        .map_err(|e| e.to_string())?;
    match out.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err("Git check-ignore failed".into()),
    }
}
pub fn root(dir: &Path) -> bool {
    git(dir, &["rev-parse", "--show-toplevel"])
        .ok()
        .is_some_and(|s| fs::canonicalize(s.trim()).ok() == fs::canonicalize(dir).ok())
}
pub fn clean(dir: &Path) -> Res<String> {
    if !root(dir) {
        return Err("Откройте корень Git-репозитория / Open a Git repository root".into());
    }
    if !git(dir, &["status", "--porcelain", "--untracked-files=normal"])?.is_empty() {
        return Err(
            "Сохраните изменения в коммите перед сборкой / Commit local changes first".into(),
        );
    }
    Ok(git(dir, &["rev-parse", "--verify", "HEAD"])?
        .trim()
        .to_owned())
}
pub fn init(dir: &Path, demo: bool) -> Res<()> {
    if fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .next()
        .is_some()
        || git(dir, &["rev-parse", "--show-toplevel"]).is_ok()
    {
        return Err("Нужна новая пустая папка вне Git / Select an empty folder outside Git".into());
    }
    git(dir, &["init", "-b", "main"])?;
    if demo {
        fs::write(dir.join("price.js"), BEFORE).map_err(|e| e.to_string())?;
        git(dir, &["add", "price.js"])?;
    }
    git(
        dir,
        &[
            "-c",
            "user.name=AXIOM",
            "-c",
            "user.email=local@axiom.invalid",
            "commit",
            "--no-gpg-sign",
            "--allow-empty",
            "-m",
            "Initial workspace",
        ],
    )?;
    Ok(())
}
const BEFORE: &str =
    "export function price(total, discountPercent) {\n  return total - discountPercent;\n}\n";
pub fn example(dir: &Path) -> Res<()> {
    let path = dir.join("price.js");
    if fs::read_to_string(&path)
        .map_err(|e| e.to_string())?
        .replace("\r\n", "\n")
        != BEFORE
    {
        return Err("Unexpected demo content".into());
    }
    fs::write(path,"export function price(total, discountPercent) {\n  const discount = total * discountPercent / 100;\n  return total - discount;\n}\n").map_err(|e|e.to_string())
}
pub fn prepare(dir: &Path, work: &Path, base: &str) -> Res<()> {
    if work.starts_with(dir) {
        return Err("Workspace nesting is not supported".into());
    }
    git(
        dir,
        &[
            "worktree",
            "add",
            "--detach",
            work.to_str().ok_or("Invalid path")?,
            base,
        ],
    )?;
    Ok(())
}
pub fn sensitive(file: &str) -> bool {
    let name = file.to_lowercase();
    name.split(['\\', '/']).any(|s| {
        s.starts_with(".env")
            || [
                ".git",
                ".ssh",
                ".aws",
                ".npmrc",
                ".pypirc",
                "credentials",
                "auth.json",
                "secrets.json",
                "id_rsa",
                "id_ed25519",
            ]
            .contains(&s)
            || s.ends_with(".db")
            || s.ends_with(".sqlite")
            || s.ends_with(".keystore")
            || [".key", ".pem", ".pfx", ".p12"]
                .iter()
                .any(|e| s.ends_with(e))
    })
}
pub fn patch(dir: &Path, base: &str) -> Res<String> {
    patch_limit(dir, base, 160_000)
}
pub fn patch_limit(dir: &Path, base: &str, limit: usize) -> Res<String> {
    if !root(dir) {
        return Err("Missing worktree".into());
    }
    let unknown = git(dir, &["ls-files", "-z", "--others", "--exclude-standard"])?;
    for f in unknown.split('\0').filter(|s| !s.is_empty()) {
        if sensitive(f) {
            return Err(format!("Excluded path · {f}"));
        }
    }
    if !unknown.is_empty() {
        git(dir, &["add", "--intent-to-add", "--all", "--", "."])?;
    }
    let names = git(dir, &["diff", "--name-only", "-z", base, "--"])?;
    if names.split('\0').any(sensitive) {
        return Err("Sensitive file excluded".into());
    }
    let diff = git(
        dir,
        &[
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            base,
            "--",
        ],
    )?;
    if diff.len() > limit
        || diff.lines().any(|l| {
            l.starts_with("Binary files ")
                || l.starts_with("new file mode 120000")
                || l.starts_with("new file mode 160000")
        })
    {
        return Err(
            "Большой или двоичный diff. Проверьте рабочую папку / Inspect worktree manually".into(),
        );
    }
    Ok(diff)
}
pub fn apply(dir: &Path, base: &str, diff: &str) -> Res<()> {
    if diff.is_empty() || clean(dir)? != base {
        return Err("Исходная версия изменилась / Base changed".into());
    }
    write_patch(dir, diff, false)
}
pub fn write_patch(dir: &Path, diff: &str, reverse: bool) -> Res<()> {
    for check in [true, false] {
        let mut c = command(dir);
        c.args(["apply", "--whitespace=nowarn"]);
        if reverse {
            c.arg("--reverse");
        }
        if check {
            c.arg("--check");
        }
        let mut child = c
            .arg("-")
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let input = child.stdin.take().unwrap().write_all(diff.as_bytes());
        decode(child.wait_with_output().map_err(|e| e.to_string())?)?;
        input.map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn files(dir: &Path) -> Res<Vec<String>> {
    if root(dir) {
        let listing = git(
            dir,
            &[
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
            ],
        )?;
        let mut files: Vec<String> = listing
            .split('\0')
            .filter(|p| !p.is_empty() && !sensitive(p))
            .take(25000)
            .map(str::to_owned)
            .collect();
        files.sort();
        files.dedup();
        return Ok(files);
    }
    let mut out = Vec::new();
    fn visit(root: &Path, dir: &Path, out: &mut Vec<String>, budget: &mut usize) {
        if *budget == 0 {
            return;
        }
        *budget -= 1;
        if let Ok(entries) = fs::read_dir(dir) {
            for e in entries.flatten() {
                if out.len() >= 1000 {
                    return;
                }
                let Ok(kind) = e.file_type() else { continue };
                let name = e.file_name().to_string_lossy().to_string();
                if sensitive(&name)
                    || matches!(
                        name.as_str(),
                        "target" | "node_modules" | ".venv" | "dist" | ".next" | ".idea" | ".cache"
                    )
                {
                    continue;
                }
                let path = e.path();
                if kind.is_dir()
                    && !kind.is_symlink()
                    && path.canonicalize().is_ok_and(|p| p.starts_with(root))
                {
                    visit(root, &path, out, budget)
                } else if kind.is_file() {
                    out.push(
                        path.strip_prefix(root)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/"),
                    )
                }
            }
        }
    }
    let root = dir.canonicalize().map_err(|e| e.to_string())?;
    visit(&root, &root, &mut out, &mut 400);
    out.sort();
    Ok(out)
}
pub fn read(dir: &Path, file: &str) -> Res<String> {
    let root = dir.canonicalize().map_err(|e| e.to_string())?;
    let p = root.join(file).canonicalize().map_err(|e| e.to_string())?;
    let rel = p.strip_prefix(root).map_err(|_| "Outside project")?;
    if sensitive(&rel.to_string_lossy())
        || !p.is_file()
        || p.metadata().map_err(|e| e.to_string())?.len() > 300_000
    {
        return Err("Недоступно для просмотра / Preview unavailable".into());
    }
    fs::read_to_string(p).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("новый проект");
        fs::create_dir(&dir).unwrap();
        init(&dir, true).unwrap();
        let base = clean(&dir).unwrap();
        let work = tmp.path().join("worker");
        prepare(&dir, &work, &base).unwrap();
        example(&work).unwrap();
        fs::write(work.join("new.txt"), "new\n").unwrap();
        let d = patch(&work, &base).unwrap();
        assert!(d.contains("+new"));
        assert_eq!(clean(&dir).unwrap(), base);
        fs::write(dir.join("mine"), "mine").unwrap();
        assert!(apply(&dir, &base, &d).is_err());
        fs::remove_file(dir.join("mine")).unwrap();
        apply(&dir, &base, &d).unwrap();
        assert!(read(&dir, "price.js").unwrap().contains("/ 100"));
        assert!(apply(&dir, &base, &d).is_err());
        assert!(read(&dir, "../worker/new.txt").is_err());
        assert!(sensitive("app/.env.local"));
    }
}

// Estimate uncompressed tracked bytes. Two parallel workers must both fit before
// any provider call. No automatic deletion of previous worktrees.
pub fn tree_bytes(dir: &Path, base: &str) -> Res<u64> {
    let listing = git(dir, &["ls-tree", "-r", "-l", "-z", base])?;
    listing
        .split('\0')
        .filter(|s| !s.is_empty())
        .try_fold(0u64, |sum, row| {
            let bytes = match row.split_ascii_whitespace().nth(3) {
                Some("-") => 0,
                Some(n) => n.parse::<u64>().map_err(|_| "Invalid Git tree size")?,
                None => return Err("Invalid Git tree".to_string()),
            };
            Ok(sum.saturating_add(bytes.max(4096)))
        })
}

#[cfg(windows)]
pub fn free_space(dir: &Path) -> Res<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let path: Vec<_> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut available = 0;
    // The UTF-16 buffer is NUL terminated and lives through this synchronous call.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(format!("Disk space · {}", std::io::Error::last_os_error()));
    }
    Ok(available)
}
#[cfg(not(windows))]
pub fn free_space(_dir: &Path) -> Res<u64> {
    Ok(u64::MAX)
}

pub fn check_space(available: u64, tree: u64, patch: usize, copies: usize) -> Res<()> {
    if copies == 0 {
        return Ok(());
    }
    let need = tree
        .saturating_add(patch as u64)
        .saturating_mul(copies as u64)
        .saturating_add(64 * 1024 * 1024);
    if available < need {
        return Err(format!(
            "Мало места для рабочих копий / Low disk space · {} MiB < {} MiB",
            available / 1048576,
            need.div_ceil(1048576)
        ));
    }
    Ok(())
}

#[cfg(test)]
mod space_tests {
    use super::*;
    #[test]
    fn full_batch_must_fit() {
        let mib = 1 << 20;
        assert!(check_space(80 * mib, 10 * mib, 0, 1).is_ok());
        assert!(check_space(80 * mib, 10 * mib, 0, 2).is_err());
        assert!(check_space(0, u64::MAX, 0, 0).is_ok());
        assert!(check_space(100, u64::MAX, 100, 2).is_err());
    }
}

// Let Git parse quoted paths, deletions and mode-only changes. AXIOM generates
// patches with --no-renames. Never trust a model-supplied list of changed files.
pub fn patch_paths(dir: &Path, patch: &str) -> Res<Vec<String>> {
    if patch.is_empty() {
        return Ok(vec![]);
    }
    let mut child = command(dir)
        .args(["apply", "--numstat", "-z", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(err)?;
    let mut pipe = child.stdin.take().ok_or("Missing Git stdin")?;
    let out = std::thread::scope(|s| -> Res<String> {
        let send = s.spawn(move || pipe.write_all(patch.as_bytes()));
        let result = decode(child.wait_with_output().map_err(err)?)?;
        send.join().map_err(|_| "Git input failed")?.map_err(err)?;
        Ok(result)
    })?;
    if out.is_empty() {
        return Err("Missing patch paths".into());
    }
    out.split_terminator('\0')
        .map(|row| {
            row.splitn(3, '\t')
                .nth(2)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .ok_or("Invalid patch path".into())
        })
        .collect()
}
