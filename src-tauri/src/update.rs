//! Portable Windows releases. The webview never supplies a URL, a filename or a key.
use super::*;
use std::io::{Cursor, Read, Write};
use std::process::Command;
use std::time::Duration;
use tempfile::NamedTempFile;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const ROOT: &str = "https://github.com/Reaper404-wag/AXIOM/releases/download";
const LATEST: &str = "https://api.github.com/repos/Reaper404-wag/AXIOM/releases/latest";
const MAX: usize = 80 * 1024 * 1024;
const GUI: &str = "AXIOM.exe";
const CLI: &str = "axiom-cli.exe";
const PENDING: &str = ".axiom-update-v1";
const OFF: &str = "updates.off";
const TRIAL: &str = "AXIOM_UPDATE_TRIAL";
const PUBLIC: [u8; 65] = [
    0x04, 0x84, 0x63, 0x4d, 0x2a, 0x2c, 0xa1, 0x95, 0x4b, 0xa6, 0x64, 0x13, 0xae, 0xfe, 0xa4, 0x32,
    0xf4, 0xe4, 0xde, 0x86, 0xba, 0xaf, 0x56, 0x97, 0x3c, 0xa5, 0xd5, 0x54, 0xa5, 0x75, 0xdf, 0x76,
    0xa2, 0xf2, 0x6b, 0xd1, 0x54, 0xec, 0x7a, 0xee, 0x9e, 0x9e, 0xd9, 0x2e, 0x1b, 0xf0, 0xc8, 0x16,
    0xc2, 0x21, 0xa2, 0xb4, 0xae, 0x0d, 0xd6, 0xae, 0xe9, 0x51, 0x0f, 0xc3, 0x74, 0x78, 0xe4, 0x2c,
    0x77,
];
const INVALID: &str = "Не удалось проверить обновление / Invalid update";
const STORAGE: &str =
    "Проверьте доступ к папке AXIOM и свободное место / Cannot write to application directory";
const NETWORK: &str = "GitHub недоступен / Cannot reach GitHub";
const UNAVAILABLE: &str = "Нет подписанной сборки / Signed release unavailable";

fn version(s: &str) -> Res<[u32; 3]> {
    let mut parts = [0; 3];
    let mut it = s.split('.');
    for p in &mut parts {
        let v = it.next().ok_or(INVALID)?;
        *p = v.parse().map_err(|_| INVALID)?;
        if p.to_string() != v {
            return Err(INVALID.into());
        }
    }
    if it.next().is_some() {
        return Err(INVALID.into());
    }
    Ok(parts)
}
fn release(data: &Value) -> Res<Option<String>> {
    release_for(data, VERSION)
}
fn release_for(data: &Value, installed: &str) -> Res<Option<String>> {
    if data["draft"] != false || data["prerelease"] != false || data["author"]["id"] != 141778743 {
        return Err(INVALID.into());
    }
    let v = data["tag_name"]
        .as_str()
        .and_then(|v| v.strip_prefix('v'))
        .ok_or(INVALID)?;
    if version(v)? <= version(installed)? {
        return Ok(None);
    }
    let name = format!("AXIOM-{v}-windows-x64.zip");
    for asset in [name.clone(), format!("{name}.sig")] {
        let found = data["assets"].as_array().is_some_and(|a| {
            a.iter()
                .any(|r| r["name"] == asset && r["state"] == "uploaded")
        });
        if !found {
            return Err(UNAVAILABLE.into());
        }
    }
    Ok(Some(v.to_owned()))
}
fn trusted(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && matches!(
            url.host_str(),
            Some(
                "github.com"
                    | "api.github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
            )
        )
}
fn client() -> Res<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("AXIOM-release-check")
        .https_only(true)
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() < 5 && trusted(a.url()) {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|_| NETWORK.into())
}
async fn fetch(c: &reqwest::Client, url: &str, max: usize) -> Res<Vec<u8>> {
    let mut res = c.get(url).send().await.map_err(|_| NETWORK)?;
    if res.status() != reqwest::StatusCode::OK
        || res.content_length().is_some_and(|n| n > max as u64)
    {
        return Err(NETWORK.into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| NETWORK)? {
        if chunk.len() > max - bytes.len() {
            return Err(INVALID.into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
fn verify(key: &[u8], v: &str, archive: &[u8], sig: &[u8]) -> Res<()> {
    version(v)?;
    if archive.is_empty() || archive.len() > MAX || sig.len() != 64 {
        return Err(INVALID.into());
    }
    let signed = format!("AXIOM/windows-x64/{v}/{}", editor::digest(archive));
    ring::signature::UnparsedPublicKey::new(&ring::signature::ECDSA_P256_SHA256_FIXED, key)
        .verify(signed.as_bytes(), sig)
        .map_err(|_| INVALID.into())
}
struct Package {
    v: String,
    zip: Vec<u8>,
}
impl Package {
    fn load(root: &Path) -> Res<Self> {
        let path = root.join(PENDING);
        let meta = fs::symlink_metadata(&path).map_err(err)?;
        if !meta.file_type().is_file() || meta.len() > (MAX + 128) as u64 {
            return Err(INVALID.into());
        }
        let mut f = fs::File::open(path).map_err(err)?;
        let mut n = [0];
        f.read_exact(&mut n).map_err(err)?;
        let mut label = vec![0; n[0] as usize];
        f.read_exact(&mut label).map_err(err)?;
        let v = String::from_utf8(label).map_err(|_| INVALID)?;
        let mut sig = [0; 64];
        f.read_exact(&mut sig).map_err(err)?;
        let mut zip = vec![];
        f.take(MAX as u64 + 1).read_to_end(&mut zip).map_err(err)?;
        verify(&PUBLIC, &v, &zip, &sig)?;
        Ok(Self { v, zip })
    }
    fn stage(root: &Path, v: &str, zip: &[u8], sig: &[u8]) -> Res<()> {
        verify(&PUBLIC, v, zip, sig)?;
        let mut f = NamedTempFile::new_in(root).map_err(|_| STORAGE)?;
        for b in [&[v.len() as u8][..], v.as_bytes(), sig, zip] {
            f.write_all(b).map_err(|_| STORAGE)?;
        }
        f.as_file().sync_all().map_err(|_| STORAGE)?;
        f.persist(root.join(PENDING)).map_err(|_| STORAGE)?;
        Ok(())
    }
    // Fixed members only. No path, mode or link from the archive is applied.
    fn binary(&self, name: &str) -> Res<Vec<u8>> {
        if !matches!(name, GUI | CLI) {
            return Err(INVALID.into());
        }
        let mut zip = zip::ZipArchive::new(Cursor::new(&self.zip)).map_err(|_| INVALID)?;
        let item = zip.by_name(&format!("AXIOM/{name}")).map_err(|_| INVALID)?;
        let expected = item.size();
        if !item.is_file() || expected > MAX as u64 {
            return Err(INVALID.into());
        }
        let mut b = vec![];
        item.take(MAX as u64 + 1)
            .read_to_end(&mut b)
            .map_err(|_| INVALID)?;
        if b.len() as u64 != expected || !b.starts_with(b"MZ") {
            return Err(INVALID.into());
        }
        Ok(b)
    }
}
fn enabled(home: &Path) -> bool {
    !home.join(OFF).exists()
}
fn folder() -> Res<PathBuf> {
    std::env::current_exe()
        .map_err(err)?
        .parent()
        .map(Path::to_owned)
        .ok_or_else(|| STORAGE.into())
}
async fn latest(c: &reqwest::Client) -> Res<Value> {
    let data = fetch(c, LATEST, 2 * 1024 * 1024).await?;
    serde_json::from_slice(&data).map_err(|_| INVALID.into())
}
pub fn check_version() -> Res<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(err)?;
    let data = rt.block_on(async { latest(&client()?).await })?;
    let next = release(&data)?;
    println!(
        "{}",
        json!({"installed":VERSION,"available":next,"latest":data["tag_name"]})
    );
    Ok(())
}
async fn check(root: &Path, cached: bool, installed: &str) -> Res<Option<String>> {
    if cached && root.join(PENDING).is_file() {
        if let Ok(pkg) = Package::load(root) {
            if version(&pkg.v)? > version(installed)? {
                return Ok(Some(pkg.v));
            }
        }
    }
    let c = client()?;
    let json = latest(&c).await?;
    let Some(v) = release_for(&json, installed)? else {
        return Ok(None);
    };
    let url = format!("{ROOT}/v{v}/AXIOM-{v}-windows-x64.zip");
    let sig = fetch(&c, &format!("{url}.sig"), 64).await?;
    if sig.len() != 64 {
        return Err(INVALID.into());
    }
    let zip = fetch(&c, &url, MAX).await?;
    Package::stage(root, &v, &zip, &sig)?;
    Ok(Some(v))
}
#[tauri::command]
pub async fn software_update(state: State<'_, Engine>, op: String) -> Res<Value> {
    let _guard = state.updater.lock().await;
    let root = folder()?;
    let flag = state.home.join(OFF);
    let mut pending = None;
    let failed = state.home.join(FAIL);
    match op.as_str() {
        "enable" => {
            if flag.exists() {
                fs::remove_file(flag).map_err(err)?;
            }
        }
        "disable" => {
            fs::write(flag, b"off").map_err(err)?;
        }
        "check" | "auto" if enabled(&state.home) => {
            if op == "auto" && failed.is_file() {
                return Err("Установка не удалась. Проверьте обновления вручную / Installation failed. Check manually".into());
            }
            let result = check(&root, !failed.exists(), VERSION).await;
            state.trace(TestEvent::UpdateCheck, result.as_ref().err());
            pending = result?;
            if pending.is_some() && failed.exists() {
                fs::remove_file(failed).map_err(err)?;
            }
        }
        "status" | "auto" => {}
        _ => return Err("Turn on updates first".into()),
    }
    Ok(json!({"version":VERSION,"enabled":enabled(&state.home),"pending":pending}))
}

// Apply only at startup. The old GUI launches the verified next CLI from
// a fresh sibling directory, then exits to release both Windows images.
pub(crate) fn home() -> Res<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(STORAGE)?)
            .join("local.axiom.workbench"),
    )
}
const FAIL: &str = "update-failed";
const PREFIX: &str = ".axiom-install-";
fn stage_name(s: &str) -> bool {
    s.strip_prefix(PREFIX)
        .is_some_and(|tail| tail.len() == 12 && tail.bytes().all(|b| b.is_ascii_alphanumeric()))
}
fn write_new(path: &Path, b: &[u8]) -> Res<()> {
    let mut f = fs::File::create_new(path).map_err(err)?;
    f.write_all(b).map_err(err)?;
    f.sync_all().map_err(err)
}
fn exclusive(data: &Path) -> Res<fs::File> {
    fs::create_dir_all(data).map_err(err)?;
    let f = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .read(true)
        .open(data.join("active.lock"))
        .map_err(err)?;
    f.try_lock().map_err(err)?;
    Ok(f)
}
fn prepare(root: &Path, data: &Path) -> Res<bool> {
    if !enabled(data) || data.join(FAIL).exists() || !root.join(PENDING).is_file() {
        return Ok(false);
    }
    let Ok(_lock) = exclusive(data) else {
        return Ok(false);
    };
    let p = Package::load(root)?;
    if version(&p.v)? <= version(VERSION)? {
        fs::remove_file(root.join(PENDING)).map_err(err)?;
        return Ok(false);
    }
    let dir = tempfile::Builder::new()
        .prefix(PREFIX)
        .rand_bytes(12)
        .tempdir_in(root)
        .map_err(err)?;
    let helper = dir.path().join(CLI);
    write_new(&helper, &p.binary(CLI)?)?;
    let mut cmd = Command::new(helper);
    ws::hide(&mut cmd);
    cmd.current_dir(dir.path())
        .arg("finish-update")
        .spawn()
        .map_err(err)?;
    let _ = dir.keep();
    Ok(true)
}
pub fn boot() -> bool {
    if !cfg!(target_os = "windows") || std::env::var_os(TRIAL).is_some() || cfg!(debug_assertions) {
        return false;
    }
    let (Ok(root), Ok(data)) = (folder(), home()) else {
        return false;
    };
    if !std::env::current_exe()
        .is_ok_and(|p| p.file_name().is_some_and(|s| s.eq_ignore_ascii_case(GUI)))
    {
        return false;
    }
    prepare(&root, &data).unwrap_or_else(|_| {
        let _ = fs::write(data.join(FAIL), b"1");
        false
    })
}

// Back up the two installed binaries only. Each replacement is a same-volume
// atomic rename. On an error restore the already installed subset in reverse.
struct Backup {
    target: PathBuf,
    old: Option<tempfile::TempPath>,
}
fn replace(root: &Path, name: &str, bytes: &[u8]) -> Res<Backup> {
    let target = root.join(name);
    let old = match fs::symlink_metadata(&target) {
        Ok(m) if m.is_file() && m.len() <= MAX as u64 => {
            let mut f = NamedTempFile::new_in(root).map_err(err)?;
            std::io::copy(&mut fs::File::open(&target).map_err(err)?, &mut f).map_err(err)?;
            f.as_file().sync_all().map_err(err)?;
            Some(f.into_temp_path())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && name == CLI => None,
        _ => return Err(STORAGE.into()),
    };
    let mut fresh = NamedTempFile::new_in(root).map_err(err)?;
    fresh.write_all(bytes).map_err(err)?;
    fresh.as_file().sync_all().map_err(err)?;
    let mut tmp = fresh.into_temp_path();
    for attempt in 0..50 {
        match tmp.persist(&target) {
            Ok(()) => return Ok(Backup { target, old }),
            Err(failure) if attempt < 49 => {
                tmp = failure.path;
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(_) => return Err(STORAGE.into()),
        }
    }
    unreachable!()
}
fn swap(root: &Path, p: &Package, ready: impl FnOnce() -> Res<()>) -> Res<()> {
    let gui = p.binary(GUI)?;
    let cli = p.binary(CLI)?;
    let mut backups = vec![];
    let result = (|| {
        backups.push(replace(root, CLI, &cli)?);
        backups.push(replace(root, GUI, &gui)?);
        ready()
    })();
    if result.is_err() {
        let mut failed = false;
        for b in backups.into_iter().rev() {
            if let Some(path) = b.old {
                if let Err(f) = path.persist(&b.target) {
                    // A locked destination must not discard the only prior copy.
                    let _ = f.path.keep();
                    failed = true;
                }
            } else if fs::remove_file(b.target).is_err() {
                failed = true
            }
        }
        if failed {
            return Err("Rollback failed".into());
        }
    }
    result
}
fn launch(root: &Path, stage: &Path) -> Res<()> {
    let name = stage.file_name().ok_or(INVALID)?;
    let mut child = Command::new(root.join(GUI))
        .current_dir(root)
        .env(TRIAL, name)
        .spawn()
        .map_err(err)?;
    // Do not kill a slow client or replace a GUI that has begun work.
    loop {
        if stage.join("ready").is_file() {
            return Ok(());
        }
        if child.try_wait().map_err(err)?.is_some() {
            return if stage.join("ready").is_file() {
                Ok(())
            } else {
                Err("Startup failed".into())
            };
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
pub fn finish() -> Res<()> {
    let stage = folder()?;
    if !stage
        .file_name()
        .and_then(|v| v.to_str())
        .is_some_and(stage_name)
    {
        return Err(INVALID.into());
    }
    let root = stage.parent().ok_or(INVALID)?;
    let data = home()?;
    let p = Package::load(root)?;
    if !enabled(&data) {
        return Err("Updates disabled".into());
    }
    if p.v != VERSION
        || p.binary(CLI)? != fs::read(std::env::current_exe().map_err(err)?).map_err(err)?
    {
        return Err(INVALID.into());
    }
    let mut guard = None;
    for _ in 0..100 {
        if let Ok(g) = exclusive(&data) {
            guard = Some(g);
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if guard.is_none() {
        return Err("Busy".into());
    }
    let result = swap(root, &p, || {
        drop(guard.take());
        launch(root, &stage)
    });
    drop(guard);
    if result.is_ok() {
        let _ = fs::remove_file(root.join(PENDING));
    } else {
        let _ = fs::write(data.join(FAIL), b"1");
        let _ = launch(root, &stage);
    }
    result
}

// A successful frontend snapshot is the health signal for the waiting installer.
pub fn ready() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let Ok(name) = std::env::var(TRIAL) else {
            return;
        };
        if !stage_name(&name) {
            return;
        }
        let Ok(root) = folder() else { return };
        let stage = root.join(name);
        if !fs::symlink_metadata(&stage).is_ok_and(|m| m.file_type().is_dir()) {
            return;
        }
        if write_new(&stage.join("ready"), b"1").is_err() {
            return;
        }
        std::thread::spawn(move || {
            for _ in 0..120 {
                std::thread::sleep(Duration::from_millis(250));
                if fs::remove_file(stage.join(CLI)).is_ok() {
                    let _ = fs::remove_file(stage.join("ready"));
                    let _ = fs::remove_dir(&stage);
                    break;
                }
            }
        });
    });
}
pub fn verify_release(path: &Path) -> Res<()> {
    let name = path.file_name().and_then(|n| n.to_str()).ok_or(INVALID)?;
    let v = name
        .strip_prefix("AXIOM-")
        .and_then(|s| s.strip_suffix("-windows-x64.zip"))
        .ok_or(INVALID)?;
    let mut zip = vec![];
    fs::File::open(path)
        .map_err(err)?
        .take(MAX as u64 + 1)
        .read_to_end(&mut zip)
        .map_err(err)?;
    let sig = fs::read(path.with_extension("zip.sig")).map_err(err)?;
    verify(&PUBLIC, v, &zip, &sig)?;
    let p = Package { v: v.into(), zip };
    println!(
        "{}",
        json!({"version":v,"sha256":editor::digest(&p.zip),"gui":editor::digest(p.binary(GUI)?),"cli":editor::digest(p.binary(CLI)?)})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    // Opt-in release test. Stages only into a new temporary directory,
    // never launches an executable and never overwrites an installation.
    #[tokio::test]
    #[ignore = "requires the matching public release and GitHub access"]
    async fn stage_published_upgrade() {
        let previous = std::env::var("AXIOM_PREVIOUS_RELEASE").unwrap();
        assert!(version(&previous).unwrap() < version(VERSION).unwrap());
        let target = PathBuf::from(std::env::var_os("AXIOM_RELEASE_TEST_PARENT").unwrap())
            .canonicalize()
            .unwrap();
        let dir = tempfile::Builder::new()
            .prefix("published-upgrade-")
            .tempdir_in(target)
            .unwrap();
        let v = check(dir.path(), false, &previous).await.unwrap().unwrap();
        assert_eq!(v, VERSION);
        let pkg = Package::load(dir.path()).unwrap();
        assert_eq!(pkg.v, VERSION);
        assert!(pkg.binary(GUI).is_ok() && pkg.binary(CLI).is_ok());
        println!("Verified {} -> {} in {:?}", previous, VERSION, dir.keep());
    }
    fn fixture() -> Package {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, b) in [
            ("AXIOM/AXIOM.exe", "MZ-new-gui"),
            ("AXIOM/axiom-cli.exe", "MZ-new-cli"),
            ("AXIOM/../axiom.db", "junk"),
            ("AXIOM/user.txt", "overwritten"),
        ] {
            w.start_file(
                name,
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated),
            )
            .unwrap();
            w.write_all(b.as_bytes()).unwrap();
        }
        Package {
            v: "99.1.0".into(),
            zip: w.finish().unwrap().into_inner(),
        }
    }
    #[test]
    fn trust_only_stable_versions_from_official_publisher() {
        let v = "99.1.0";
        let filename = format!("AXIOM-{v}-windows-x64.zip");
        let mut meta = json!({"draft":false,"prerelease":false,"author":{"id":141778743},"tag_name":"v99.1.0",
 "assets":[{"name":filename,"state":"uploaded"},{"name":format!("{filename}.sig"),"state":"uploaded"}]});
        assert_eq!(release(&meta).unwrap(), Some(v.into()));
        assert!(version("0.100.0").unwrap() > version("0.99.9").unwrap());
        for bad in [
            "01.1.0",
            "9.2",
            "1.2.3-beta",
            "1.2.3/extra",
            "1.2.3.4",
            "+9.1.1",
        ] {
            assert!(version(bad).is_err())
        }
        for url in [
            "http://github.com/download",
            "https://github.com.attacker.invalid",
            "https://example.invalid",
            "https://user@github.com",
            "https://github.com:8080",
        ] {
            assert!(!trusted(&url.parse().unwrap()));
        }
        meta["prerelease"] = json!(true);
        assert!(release(&meta).is_err());
        meta["prerelease"] = json!(false);
        meta["tag_name"] = json!(format!("v{VERSION}"));
        assert!(release(&meta).unwrap().is_none());
        meta["tag_name"] = json!("v0.0.1");
        assert!(release(&meta).unwrap().is_none());
        meta["tag_name"] = json!("v99.1.0");
        meta["author"]["id"] = json!(1);
        assert!(release(&meta).is_err());
        meta["author"]["id"] = json!(141778743);
        meta["assets"][1]["state"] = json!("started");
        assert!(release(&meta).is_err());
    }
    #[test]
    fn signatures_bind_version_and_all_archive_bytes() {
        use ring::{
            rand::SystemRandom,
            signature::{self, KeyPair},
        };
        let rng = SystemRandom::new();
        let alg = &signature::ECDSA_P256_SHA256_FIXED_SIGNING;
        let pk = signature::EcdsaKeyPair::generate_pkcs8(alg, &rng).unwrap();
        let key = signature::EcdsaKeyPair::from_pkcs8(alg, pk.as_ref(), &rng).unwrap();
        let p = fixture();
        let signed = format!("AXIOM/windows-x64/{}/{}", p.v, editor::digest(&p.zip));
        let sig = key.sign(&rng, signed.as_bytes()).unwrap();
        let public = key.public_key().as_ref();
        assert!(verify(public, &p.v, &p.zip, sig.as_ref()).is_ok());
        assert!(verify(public, "99.2.0", &p.zip, sig.as_ref()).is_err());
        assert!(verify(public, &p.v, &p.zip[1..], sig.as_ref()).is_err());
        assert!(verify(&PUBLIC, &p.v, &p.zip, sig.as_ref()).is_err());
        let d = tempfile::tempdir().unwrap();
        assert!(Package::stage(d.path(), &p.v, &p.zip, sig.as_ref()).is_err());
        assert!(!d.path().join(PENDING).exists());
    }
    #[test]
    fn swap_rolls_back_both_files_then_replaces_only_the_pair() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        for file in [GUI, CLI, "user.txt", "axiom.db"] {
            write_new(&dir.join(file), b"original").unwrap()
        }
        let p = fixture();
        assert!(p.binary("../axiom.db").is_err());
        assert!(swap(dir, &p, || Err("boot failure".into())).is_err());
        for file in [GUI, CLI, "user.txt", "axiom.db"] {
            assert_eq!(fs::read(dir.join(file)).unwrap(), b"original");
        }
        swap(dir, &p, || Ok(())).unwrap();
        assert_eq!(fs::read(dir.join(GUI)).unwrap(), b"MZ-new-gui");
        assert_eq!(fs::read(dir.join(CLI)).unwrap(), b"MZ-new-cli");
        for file in ["user.txt", "axiom.db"] {
            assert_eq!(fs::read(dir.join(file)).unwrap(), b"original");
        }
        assert_eq!(dir.read_dir().unwrap().count(), 4);
    }
    #[test]
    fn partial_swap_and_disabled_or_busy_startup() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let data = root.join("local");
        fs::create_dir(&data).unwrap();
        fs::create_dir(root.join(GUI)).unwrap();
        write_new(&root.join(CLI), b"previous").unwrap();
        assert!(swap(root, &fixture(), || Ok(())).is_err());
        assert_eq!(fs::read(root.join(CLI)).unwrap(), b"previous");
        write_new(&root.join(PENDING), b"broken").unwrap();
        let g = exclusive(&data).unwrap();
        assert!(!prepare(root, &data).unwrap());
        drop(g);
        assert!(prepare(root, &data).is_err());
        write_new(&data.join(OFF), b"off").unwrap();
        assert!(!prepare(root, &data).unwrap());
        let tmp = tempfile::Builder::new()
            .prefix(PREFIX)
            .rand_bytes(12)
            .tempdir_in(root)
            .unwrap();
        assert!(stage_name(
            tmp.path().file_name().unwrap().to_str().unwrap()
        ));
        assert!(!stage_name("../AXIOM"));
    }
}
