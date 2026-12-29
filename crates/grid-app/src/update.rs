//! In-app update of the player build (backlog row 131, docs/UPDATES.md): an
//! asked-for, at most daily check of DRIG's own GitHub releases, a verified
//! download beside the program and a swap with a health check and rollback
//! after the menu closes. Never touches GRID's files.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The menu's exit code for "restart to install" (front_end_host returns it
/// to `main`, which calls [`after_exit`]).
pub const RESTART: i32 = 23;

/// The owner's minisign public key (docs/UPDATES.md section 4). None: no key
/// yet, so releases are checked by their SHA-256 only.
pub const RELEASE_KEY: Option<&str> = None;

const API: &str = "https://api.github.com/repos/PipeKnight/drig-race-driver/releases/latest";
const PAGE: &str = "https://github.com/PipeKnight/drig-race-driver/releases/tag/";
const DOWNLOAD: &str = "https://github.com/PipeKnight/drig-race-driver/releases/download/";
const SUMS: &str = "SHA256SUMS.txt";
const DAY: u64 = 86_400;
/// The hand-off to the new program: the file it writes once healthy.
const HEALTH_ENV: &str = "DRIG_UPDATE_HEALTH";
/// The hand-off to the old program after a rollback: the version that failed.
const FAILED_ENV: &str = "DRIG_UPDATE_FAILED";
const HEALTH_LIMIT: Duration = Duration::from_secs(60);
/// The menu has drawn frames for this long: the new program is healthy.
const HEALTHY_AFTER: f32 = 0.25;

pub type Version = (u32, u32, u32);

/// `vX.Y.Z` or `X.Y.Z`, digits only.
pub fn parse_version(tag: &str) -> Option<Version> {
    let mut parts = tag.strip_prefix('v').unwrap_or(tag).split('.');
    let mut next = || {
        parts
            .next()
            .filter(|p| !p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|p| p.parse().ok())
    };
    let version = (next()?, next()?, next()?);
    parts.next().is_none().then_some(version)
}

fn shown((a, b, c): Version) -> String {
    format!("{a}.{b}.{c}")
}

fn running() -> Version {
    parse_version(crate::player::VERSION).unwrap_or((0, 0, 0))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Ask once in the menu (player default).
    Ask,
    On,
    Off,
}

/// `[update] check` for this build: never under RecompLauncher or on
/// Android; developer builds never ask.
pub fn mode(setting: Option<&str>, developer: bool, launcher: bool, android: bool) -> Mode {
    if android || launcher {
        return Mode::Off;
    }
    match setting {
        Some("on") => Mode::On,
        Some("off") => Mode::Off,
        _ if developer => Mode::Off,
        _ => Mode::Ask,
    }
}

/// What the menu needs: the mode, the last request and the settings file.
#[derive(bevy::prelude::Resource, Clone, Debug)]
pub struct Config {
    pub mode: Mode,
    pub last: Option<u64>,
    pub settings: PathBuf,
}

pub fn config(profile: &crate::settings::Settings, settings: PathBuf) -> Config {
    let launcher = std::env::var_os("RECOMPLAUNCHER").is_some_and(|v| v == "1");
    Config {
        mode: mode(
            profile.update_check.as_deref(),
            crate::dev::ENABLED,
            launcher,
            cfg!(target_os = "android"),
        ),
        last: profile.update_last_check,
        settings,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    pub url: String,
    /// GitHub's own digest, lower-case hex, when the API gives one.
    pub digest: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: Version,
    /// This platform's installable file; None: link only.
    pub asset: Option<Asset>,
    pub sums: Option<String>,
    pub signature: Option<String>,
}

/// The file this package installs from a release, by version: the Windows
/// exe, or the AppImage when running from one.
fn asset_name(version: Version, appimage: bool) -> Option<String> {
    let v = shown(version);
    if cfg!(windows) {
        Some(format!("DRIG-v{v}-windows-x86_64.exe"))
    } else if cfg!(target_os = "linux") && appimage {
        Some(format!("DRIG-v{v}-x86_64.AppImage"))
    } else {
        None
    }
}

/// The file an install replaces: the running exe on Windows, `$APPIMAGE`
/// on Linux; none for developer builds, macOS, Android and tar.gz.
fn install_target() -> Option<PathBuf> {
    if crate::dev::ENABLED || cfg!(target_os = "android") {
        return None;
    }
    if cfg!(windows) {
        return std::env::current_exe().ok();
    }
    if cfg!(target_os = "linux") {
        return std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && p.is_file());
    }
    None
}

/// GitHub's `releases/latest` answer. Download URLs must be this
/// repository's release files of this tag.
pub fn parse_release(json: &str, appimage: bool) -> Result<Release, String> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("json: {e}"))?;
    let tag = value["tag_name"].as_str().ok_or("no tag_name")?;
    if value["draft"].as_bool() == Some(true) || value["prerelease"].as_bool() == Some(true) {
        return Err("draft or pre-release".into());
    }
    let version = parse_version(tag).ok_or_else(|| format!("tag {tag:?} is not vX.Y.Z"))?;
    let prefix = format!("{DOWNLOAD}v{}/", shown(version));
    let assets = value["assets"].as_array().ok_or("no assets")?;
    let find = |name: &str| -> Result<Option<Asset>, String> {
        let Some(a) = assets.iter().find(|a| a["name"].as_str() == Some(name)) else {
            return Ok(None);
        };
        let url = a["browser_download_url"].as_str().unwrap_or_default();
        if url != format!("{prefix}{name}") {
            return Err(format!("{name}: download URL {url:?} is not DRIG's release"));
        }
        let digest = a["digest"]
            .as_str()
            .and_then(|d| d.strip_prefix("sha256:"))
            .map(str::to_ascii_lowercase)
            .filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()));
        Ok(Some(Asset {
            name: name.into(),
            size: a["size"].as_u64().ok_or_else(|| format!("{name}: no size"))?,
            url: url.into(),
            digest,
        }))
    };
    let asset = match asset_name(version, appimage) {
        Some(name) => find(&name)?,
        None => None,
    };
    Ok(Release {
        version,
        asset,
        sums: find(SUMS)?.map(|a| a.url),
        signature: find(&format!("{SUMS}.minisig"))?.map(|a| a.url),
    })
}

/// The hash `SHA256SUMS.txt` lists for `name` (`<hex> *<name>` or
/// `<hex>  <name>`).
pub fn sums_entry(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hex, file) = line.trim().split_once(' ')?;
        let file = file.trim_start().trim_start_matches('*');
        (file == name && hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| hex.to_ascii_lowercase())
    })
}

/// `SHA256SUMS.txt` signed by the release key (prehashed minisign only).
pub fn signature_ok(key: &str, sums: &[u8], signature: &str) -> Result<(), String> {
    let key = minisign_verify::PublicKey::from_base64(key).map_err(|e| format!("key: {e}"))?;
    let signature = minisign_verify::Signature::decode(signature).map_err(|e| format!("signature: {e}"))?;
    key.verify(sums, &signature, false).map_err(|e| format!("signature: {e}"))
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    use sha2::Digest;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = sha2::Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Checks the downloaded file against the sums file, GitHub's digest and
/// the size.
pub fn verify_file(path: &Path, asset: &Asset, sums: &str) -> Result<(), String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size != asset.size {
        return Err(format!("size {size}, release says {}", asset.size));
    }
    let want = sums_entry(sums, &asset.name).ok_or("not in SHA256SUMS.txt")?;
    let have = sha256_file(path).map_err(|e| e.to_string())?;
    if have != want {
        return Err("hash_mismatch".into());
    }
    if asset.digest.as_ref().is_some_and(|d| *d != have) {
        return Err("github_digest_mismatch".into());
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Idle,
    Available(Release),
    Downloading { release: Release, percent: u32 },
    Ready(Release),
    Failed { version: Version, why: String },
    /// This program was started again after `version` failed to start.
    RolledBack { version: String },
}

static STATE: Mutex<Status> = Mutex::new(Status::Idle);
static BEGUN: AtomicBool = AtomicBool::new(false);
static CHECKED: AtomicBool = AtomicBool::new(false);
static ASKED: AtomicBool = AtomicBool::new(false);
static HEALTHY: AtomicBool = AtomicBool::new(false);
/// `last_check` to save from the menu's thread (settings writes stay on one
/// thread).
static PENDING_SAVE: Mutex<Option<u64>> = Mutex::new(None);

fn state() -> std::sync::MutexGuard<'static, Status> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn set(status: Status) {
    *state() = status;
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// The menu row's value, or None for no row.
pub fn row() -> Option<String> {
    match &*state() {
        Status::Idle => None,
        Status::Available(r) if r.asset.is_some() && install_target().is_some() => {
            Some(format!("DRIG {} available, select to install", shown(r.version)))
        }
        Status::Available(r) => Some(format!("DRIG {} available, select for the download page", shown(r.version))),
        Status::Downloading { release, percent } => {
            Some(format!("downloading {}  {percent}%", shown(release.version)))
        }
        Status::Ready(r) => Some(format!("select to restart with {}", shown(r.version))),
        Status::Failed { version, why } => {
            Some(format!("{} not installed ({why}), select for the download page", shown(*version)))
        }
        Status::RolledBack { version } => Some(format!(
            "{version} failed to start, kept {}; select for the download page",
            crate::player::VERSION
        )),
    }
}

/// Once per process at the first menu: the rollback note, and leftovers of
/// an earlier install removed (not while this program is the one on trial).
fn begin() {
    if BEGUN.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Some(version) = std::env::var_os(FAILED_ENV) {
        let version = version.to_string_lossy().chars().filter(|c| c.is_ascii_digit() || *c == '.').collect::<String>();
        println!("update_swap step=rolled_back failed={version}");
        set(Status::RolledBack { version });
    }
    if std::env::var_os(HEALTH_ENV).is_some() {
        return;
    }
    if let Some(target) = install_target() {
        for suffix in [".old", ".failed", ".download"] {
            let leftover = with_suffix(&target, suffix);
            if leftover.is_file() {
                let result = std::fs::remove_file(&leftover);
                println!("update_swap step=cleanup file={} ok={}", leftover.display(), result.is_ok());
            }
        }
    }
}

/// The menu's frame: start-of-process work, the health report, the check
/// when due, and the pending settings write. `elapsed`: the menu's seconds.
pub fn tick(config: Option<&Config>, elapsed: f32) {
    begin();
    if elapsed >= HEALTHY_AFTER && !HEALTHY.swap(true, Ordering::Relaxed)
        && let Some(file) = std::env::var_os(HEALTH_ENV)
    {
        let ok = std::fs::write(&file, crate::player::VERSION).is_ok();
        println!("update_health ok={ok}");
    }
    let Some(config) = config else {
        return;
    };
    if config.mode == Mode::On {
        start_check(config.last);
    }
    let pending = PENDING_SAVE.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(time) = pending
        && let Err(error) = save(&config.settings, &[("last_check", Some(time.to_string()))])
    {
        println!("update_check save_failed error={error:?}");
    }
}

/// The question's text (Race Day and the career's main menu).
pub const QUESTION: &str =
    "Look for new DRIG versions on GitHub once a day? Only the request is sent; nothing installs without your choice.";

/// True once per process when the menu should ask (mode `ask`).
pub fn ask_due(config: &Config) -> bool {
    config.mode == Mode::Ask && !ASKED.swap(true, Ordering::Relaxed)
}

/// The player's answer to "check for new versions?".
pub fn answer(yes: bool, config: &Config) {
    let value = if yes { "on" } else { "off" };
    let saved = save(&config.settings, &[("check", Some(value.into()))]);
    println!("update_check asked answer={value} saved={}", saved.is_ok());
    if yes {
        start_check(config.last);
    }
}

fn save(path: &Path, keys: &[(&str, Option<String>)]) -> Result<(), String> {
    let old = match grid_formats::game_fs::read_to_string(path) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let new = crate::settings::with_keys(&old, "update", keys);
    let mut check = crate::settings::Settings::new();
    check.apply(&new, path.parent().unwrap_or(Path::new(".")))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    crate::settings::write_replacing(path, new).map_err(|e| format!("{}: {e}", path.display()))
}

/// The system curl, never one from the game folder: CreateProcess looks in
/// the program's folder first, so Windows gets the absolute path.
fn curl() -> Command {
    let exe = if cfg!(windows) {
        std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join(r"System32\curl.exe")
    } else if Path::new("/usr/bin/curl").is_file() {
        PathBuf::from("/usr/bin/curl")
    } else {
        PathBuf::from("curl")
    };
    let mut command = Command::new(exe);
    command
        .args(["--silent", "--show-error", "--fail", "--location"])
        .args(["--proto", "=https", "--proto-redir", "=https", "--tlsv1.2"])
        .args(["--user-agent", &format!("DRIG/{}", crate::player::VERSION)])
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console flashes over the game.
        command.creation_flags(0x0800_0000);
    }
    command
}

/// A small text over HTTPS into memory.
fn fetch(url: &str, seconds: u32, limit: u64) -> Result<String, String> {
    let mut command = curl();
    command.args(["--max-time", &seconds.to_string(), "--max-filesize", &limit.to_string()]);
    if url == API {
        command.args(["--header", "Accept: application/vnd.github+json"]);
    }
    let output = command
        .arg(url)
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("curl: {e}"))?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        return Err(format!("curl {}: {}", output.status, error.trim()));
    }
    if output.stdout.len() as u64 > limit {
        return Err("answer too long".into());
    }
    String::from_utf8(output.stdout).map_err(|_| "answer is not UTF-8".into())
}

/// One background request for the latest release, once per process and
/// at most once a day.
fn start_check(last: Option<u64>) {
    if CHECKED.swap(true, Ordering::Relaxed) {
        return;
    }
    let time = now();
    if let Some(last) = last
        && last <= time
        && time - last < DAY
    {
        println!("update_check result=skipped last_check={last}");
        return;
    }
    let appimage = cfg!(target_os = "linux") && install_target().is_some();
    std::thread::spawn(move || {
        let current = running();
        let result = fetch(API, 10, 1 << 20).and_then(|json| parse_release(&json, appimage));
        match result {
            Ok(release) => {
                *PENDING_SAVE.lock().unwrap_or_else(|e| e.into_inner()) = Some(time);
                let newer = release.version > current;
                println!(
                    "update_check result={} version={} latest={} installable={}",
                    if newer { "newer" } else { "current" },
                    shown(current),
                    shown(release.version),
                    release.asset.is_some()
                );
                if newer {
                    let mut state = state();
                    if matches!(*state, Status::Idle) {
                        *state = Status::Available(release);
                    }
                }
            }
            Err(error) => println!("update_check result=failed version={} error={error:?}", shown(current)),
        }
    });
}

/// What Select on the update row did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selected {
    Nothing,
    /// Leave the menu with [`RESTART`].
    Restart,
}

pub fn select() -> Selected {
    let status = state().clone();
    match status {
        Status::Available(release) => match (release.asset.clone(), install_target()) {
            (Some(asset), Some(target)) => {
                set(Status::Downloading {
                    release: release.clone(),
                    percent: 0,
                });
                std::thread::spawn(move || download(release, asset, target));
            }
            _ => open_page(release.version),
        },
        Status::Ready(_) => return Selected::Restart,
        Status::Failed { version, .. } => open_page(version),
        Status::RolledBack { version } => {
            if let Some(version) = parse_version(&version) {
                open_page(version);
            }
        }
        Status::Idle | Status::Downloading { .. } => {}
    }
    Selected::Nothing
}

/// The release page in the browser (a fixed URL from the checked version).
fn open_page(version: Version) {
    let url = format!("{PAGE}v{}", shown(version));
    let mut command = if cfg!(windows) {
        let system = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let mut c = Command::new(system.join(r"System32\rundll32.exe"));
        c.arg("url.dll,FileProtocolHandler");
        c
    } else if cfg!(target_os = "macos") {
        Command::new("/usr/bin/open")
    } else {
        Command::new("xdg-open")
    };
    let result = crate::output_relay::outlives(command.arg(&url).stdin(Stdio::null())).spawn();
    println!("update_page url={url} ok={}", result.is_ok());
}

/// Shows `dir` in the system's file manager.
pub fn open_folder(dir: &Path) {
    let made = std::fs::create_dir_all(dir);
    let mut command = Command::new(if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else {
        "xdg-open"
    });
    let result = crate::output_relay::outlives(command.arg(dir).stdin(Stdio::null())).spawn();
    println!("open_folder dir={} made={} ok={}", dir.display(), made.is_ok(), result.is_ok());
}

/// The download thread: `<target>.download`, then the checks.
fn download(release: Release, asset: Asset, target: PathBuf) {
    let file = with_suffix(&target, ".download");
    let fail = |why: &str| {
        let _ = std::fs::remove_file(&file);
        println!("update_download version={} result={why}", shown(release.version));
        set(Status::Failed {
            version: release.version,
            why: why.split(':').next().unwrap_or(why).replace('_', " "),
        });
    };
    // The sums (and signature) first: small, and a release without them
    // is not downloaded at all.
    let Some(sums_url) = release.sums.as_deref() else {
        return fail("no_sha256sums");
    };
    let sums = match fetch(sums_url, 30, 64 << 10) {
        Ok(sums) => sums,
        Err(error) => return fail(&format!("sums_failed: {error}")),
    };
    if let Some(key) = RELEASE_KEY {
        let Some(url) = release.signature.as_deref() else {
            return fail("signature_missing");
        };
        match fetch(url, 30, 4 << 10).and_then(|sig| signature_ok(key, sums.as_bytes(), &sig)) {
            Ok(()) => {}
            Err(error) => return fail(&format!("signature_bad: {error}")),
        }
    }
    if std::fs::write(&file, b"").is_err() {
        return fail("folder_not_writable");
    }
    let child = curl()
        .args(["--max-time", "1800", "--max-filesize", &asset.size.to_string(), "--output"])
        .arg(&file)
        .arg(&asset.url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => return fail(&format!("curl_failed: {error}")),
    };
    let done = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) => {}
            Err(_) => break false,
        }
        let have = std::fs::metadata(&file).map_or(0, |m| m.len());
        let percent = (have.saturating_mul(100) / asset.size.max(1)).min(99) as u32;
        set(Status::Downloading {
            release: release.clone(),
            percent,
        });
        std::thread::sleep(Duration::from_millis(250));
    };
    if !done {
        return fail("download_failed");
    }
    if let Err(error) = verify_file(&file, &asset, &sums) {
        return fail(&error);
    }
    println!(
        "update_download version={} bytes={} result=verified signed={}",
        shown(release.version),
        asset.size,
        RELEASE_KEY.is_some()
    );
    set(Status::Ready(release));
}

/// After the menu's host returned `code`: [`RESTART`] swaps in the verified
/// download and hands over to it; any other code passes through.
pub fn after_exit(code: i32, args: &[String]) -> i32 {
    if code != RESTART {
        return code;
    }
    let version = match &*state() {
        Status::Ready(release) => shown(release.version),
        _ => return 0,
    };
    let Some(target) = install_target() else {
        return 0;
    };
    let health = std::env::temp_dir().join(format!("drig-update-health-{}", std::process::id()));
    match swap(&target, args, &health, HEALTH_LIMIT) {
        Ok(()) => println!("update_swap step=done version={version} result=healthy"),
        Err(error) => {
            println!("update_swap step=rollback version={version} error={error:?}");
            let restarted = crate::output_relay::outlives(&mut Command::new(&target))
                .args(args)
                .env(FAILED_ENV, &version)
                .env_remove(HEALTH_ENV)
                .spawn();
            println!("update_swap step=restart_old ok={}", restarted.is_ok());
        }
    }
    0
}

/// Linux refuses exec while any process still has the executable open for writing.
fn spawn_updated(mut spawn: impl FnMut() -> io::Result<Child>) -> io::Result<Child> {
    #[cfg(target_os = "linux")]
    for _ in 0..10 {
        match spawn() {
            Err(error) if error.kind() == io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
    spawn()
}

/// Moves `<target>.download` into place, starts it and waits for its health
/// file; on any failure the old file is back at `target` on return.
pub fn swap(target: &Path, args: &[String], health: &Path, limit: Duration) -> Result<(), String> {
    let new = with_suffix(target, ".download");
    let old = with_suffix(target, ".old");
    let failed = with_suffix(target, ".failed");
    if !new.is_file() {
        return Err("no verified download".into());
    }
    let _ = std::fs::remove_file(&old);
    let _ = std::fs::remove_file(&failed);
    let _ = std::fs::remove_file(health);
    std::fs::rename(target, &old).map_err(|e| format!("rename to .old: {e}"))?;
    let restore = |why: String| -> Result<(), String> {
        if target.exists() {
            let _ = std::fs::rename(target, &failed);
        }
        match std::fs::rename(&old, target) {
            Ok(()) => Err(why),
            Err(e) => Err(format!("{why}; restore failed: {e}")),
        }
    };
    if let Err(error) = std::fs::rename(&new, target) {
        return restore(format!("rename download: {error}"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Err(error) = std::fs::set_permissions(target, std::fs::Permissions::from_mode(0o755)) {
            return restore(format!("chmod: {error}"));
        }
    }
    println!("update_swap step=start file={}", target.display());
    let mut command = Command::new(target);
    command.args(args).env(HEALTH_ENV, health).env_remove(FAILED_ENV);
    crate::output_relay::outlives(&mut command);
    let mut child = match spawn_updated(|| command.spawn()) {
        Ok(child) => child,
        Err(error) => return restore(format!("start: {error}")),
    };
    let start = Instant::now();
    let why = loop {
        if health.is_file() {
            let _ = std::fs::remove_file(health);
            return Ok(());
        }
        if let Ok(Some(status)) = child.try_wait() {
            // It may have reported healthy just before exiting (a restart of its own).
            if health.is_file() {
                let _ = std::fs::remove_file(health);
                return Ok(());
            }
            break format!("new program exited with {status}");
        }
        if start.elapsed() > limit {
            break "no health report in time".to_string();
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_file(health);
    restore(why)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_parse_and_compare() {
        assert_eq!(parse_version("v0.1.1"), Some((0, 1, 1)));
        assert_eq!(parse_version("1.20.3"), Some((1, 20, 3)));
        for bad in ["v0.1", "v0.1.1.1", "v0.1.x", "v0.1.1-rc1", "", "v..1", "v-1.0.0"] {
            assert_eq!(parse_version(bad), None, "{bad}");
        }
        assert!(parse_version("v0.2.0") > parse_version("v0.1.9"));
        assert!(parse_version("v0.1.10") > parse_version("v0.1.9"));
        assert_eq!(parse_version(crate::player::VERSION).map(|_| ()), Some(()));
    }

    #[test]
    fn modes_follow_build_and_launcher() {
        assert_eq!(mode(None, false, false, false), Mode::Ask);
        assert_eq!(mode(Some("ask"), false, false, false), Mode::Ask);
        assert_eq!(mode(None, true, false, false), Mode::Off);
        assert_eq!(mode(Some("ask"), true, false, false), Mode::Off);
        assert_eq!(mode(Some("on"), true, false, false), Mode::On);
        assert_eq!(mode(Some("on"), false, true, false), Mode::Off);
        assert_eq!(mode(Some("on"), false, false, true), Mode::Off);
        assert_eq!(mode(Some("off"), false, false, false), Mode::Off);
    }

    fn api(tag: &str, url_tag: &str) -> String {
        let hex = "ab".repeat(32);
        let asset = |name: &str| {
            format!(
                r#"{{"name":"{name}","size":12,"browser_download_url":"https://github.com/PipeKnight/drig-race-driver/releases/download/{url_tag}/{name}","digest":"sha256:{hex}"}}"#
            )
        };
        let v = tag.trim_start_matches('v');
        format!(
            r#"{{"tag_name":"{tag}","draft":false,"prerelease":false,"assets":[{},{},{},{}]}}"#,
            asset(&format!("DRIG-v{v}-windows-x86_64.exe")),
            asset(&format!("DRIG-v{v}-x86_64.AppImage")),
            asset(&format!("DRIG-v{v}-linux-x86_64.tar.gz")),
            asset("SHA256SUMS.txt"),
        )
    }

    #[test]
    fn release_answer_picks_this_platforms_file() {
        let release = parse_release(&api("v0.2.0", "v0.2.0"), true).unwrap();
        assert_eq!(release.version, (0, 2, 0));
        assert!(release.sums.as_deref().unwrap().ends_with("/v0.2.0/SHA256SUMS.txt"));
        assert_eq!(release.signature, None);
        let asset = release.asset.clone();
        if cfg!(windows) {
            assert_eq!(asset.unwrap().name, "DRIG-v0.2.0-windows-x86_64.exe");
        } else if cfg!(target_os = "linux") {
            let asset = asset.unwrap();
            assert_eq!(asset.name, "DRIG-v0.2.0-x86_64.AppImage");
            assert_eq!(asset.digest.as_deref(), Some("ab".repeat(32).as_str()));
            // tar.gz: no install, the release page instead.
            assert_eq!(parse_release(&api("v0.2.0", "v0.2.0"), false).unwrap().asset, None);
        } else {
            assert_eq!(asset, None);
        }
    }

    #[test]
    fn release_answer_refuses_foreign_urls_and_odd_tags() {
        assert!(parse_release(&api("v0.2.0", "v0.1.0"), true).is_err());
        assert!(parse_release(&api("v0.2.0", "v0.2.0").replace("PipeKnight/drig", "x/drig"), true).is_err());
        assert!(parse_release(&api("v0.2.0", "v0.2.0").replace("https://", "http://"), true).is_err());
        assert!(parse_release(&api("v0.2.0", "v0.2.0").replace(r#""prerelease":false"#, r#""prerelease":true"#), true).is_err());
        assert!(parse_release(&api("latest", "latest"), true).is_err());
        assert!(parse_release("not json", true).is_err());
    }

    #[test]
    fn sums_lines_give_the_hash() {
        let a = "0123456789abcdef".repeat(4);
        let b = "FEDCBA9876543210".repeat(4);
        let sums = format!("{a} *DRIG-v0.2.0-windows-x86_64.exe\n{b}  DRIG-v0.2.0-x86_64.AppImage\nshort *x\n");
        assert_eq!(sums_entry(&sums, "DRIG-v0.2.0-windows-x86_64.exe"), Some(a));
        assert_eq!(sums_entry(&sums, "DRIG-v0.2.0-x86_64.AppImage"), Some(b.to_ascii_lowercase()));
        assert_eq!(sums_entry(&sums, "x"), None);
        assert_eq!(sums_entry(&sums, "DRIG-v0.2.0-windows-x86_64"), None);
    }

    #[test]
    fn minisign_signatures_verify() {
        // minisign-verify's own prehashed test vector.
        let key = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
        let signature = "untrusted comment: signature from minisign secret key\n\
RUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF/z7SrlQgXdy8ofjb7bNJJylDOocrCo8KLzZwo=\n\
trusted comment: timestamp:1556193335\tfile:test\n\
y/rUw2y8/hOUYjZU71eHp/Wo1KZ40fGy2VJEDl34XMJM+TX48Ss/17u3IvIfbVR1FkZZSNCisQbuQY+bHwhEBg==";
        assert_eq!(signature_ok(key, b"test", signature), Ok(()));
        assert!(signature_ok(key, b"tesT", signature).is_err());
        assert!(signature_ok(key, b"test", "garbage").is_err());
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("drig-update-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn downloads_are_checked_against_sums_and_digest() {
        let dir = scratch("verify");
        let file = dir.join("f.download");
        std::fs::write(&file, b"test").unwrap();
        let hash = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
        let asset = |size, digest: Option<&str>| Asset {
            name: "f.exe".into(),
            size,
            url: String::new(),
            digest: digest.map(Into::into),
        };
        let sums = format!("{hash} *f.exe\n");
        assert_eq!(verify_file(&file, &asset(4, Some(hash)), &sums), Ok(()));
        assert_eq!(verify_file(&file, &asset(4, None), &sums), Ok(()));
        assert!(verify_file(&file, &asset(5, None), &sums).is_err());
        assert_eq!(verify_file(&file, &asset(4, None), &sums.replace("9f86", "0f86")), Err("hash_mismatch".into()));
        assert!(verify_file(&file, &asset(4, Some(&"00".repeat(32))), &sums).is_err());
        assert!(verify_file(&file, &asset(4, None), "").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // macOS may kill a relocated copy of the signed system shell. Keep
    // the executable fixture in the test directory but run the installed sh.
    #[cfg(target_os = "macos")]
    fn program(dir: &Path, name: &str) -> Option<PathBuf> {
        use std::os::unix::fs::PermissionsExt;

        let path = dir.join(name);
        std::fs::write(&path, "#!/bin/sh\nexec /bin/sh \"$@\"\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        Some(path)
    }

    /// A small program the swap can start: this platform's shell, copied.
    #[cfg(not(target_os = "macos"))]
    fn program(dir: &Path, name: &str) -> Option<PathBuf> {
        let shell = if cfg!(windows) {
            PathBuf::from(std::env::var_os("SystemRoot")?).join(r"System32\cmd.exe")
        } else {
            PathBuf::from("/bin/sh")
        };
        let path = dir.join(name);
        std::fs::copy(&shell, &path).ok()?;
        Some(path)
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn updated_program_starts_after_a_writer_closes() {
        let dir = scratch("retry-busy");
        let binary = program(&dir, "drig").unwrap();
        let mut writer = Some(std::fs::OpenOptions::new().write(true).open(&binary).unwrap());
        let mut child = spawn_updated(|| {
            let result = Command::new(&binary).args(["-c", "exit 0"]).spawn();
            if writer.is_some() {
                assert_eq!(result.as_ref().unwrap_err().kind(), io::ErrorKind::ExecutableFileBusy);
                drop(writer.take());
            }
            result
        }).unwrap();
        assert!(child.wait().unwrap().success());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn swap_rolls_back_when_the_executable_stays_busy() {
        let dir = scratch("rollback-busy");
        let target = dir.join("drig");
        std::fs::write(&target, b"old").unwrap();
        let new = program(&dir, "drig.download").unwrap();
        let writer = std::fs::OpenOptions::new().write(true).open(new).unwrap();
        let health = dir.join("health");

        let error = swap(&target, &[], &health, Duration::from_secs(1)).unwrap_err();
        assert!(error.starts_with("start: "), "{error}");
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        assert!(with_suffix(&target, ".failed").is_file());
        assert!(!with_suffix(&target, ".old").exists());
        drop(writer);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn swap_keeps_a_healthy_program() {
        let dir = scratch("healthy");
        let Some(target) = program(&dir, "drig.exe") else { return };
        std::fs::write(&target, b"old").unwrap();
        let new = with_suffix(&target, ".download");
        assert!(program(&dir, "drig.exe.download").is_some());
        let health = dir.join("health");
        // The new program reports healthy at once. On Windows cmd's `echo >health`
        // exposes the file before closing its non-delete-shared handle. Publish
        // a closed file by rename so swap can consume it as soon as it appears.
        let args: Vec<String> = if cfg!(windows) {
            let ready = dir.join("ready");
            std::fs::write(&ready, b"ok").unwrap();
            vec![
                "/d".into(), "/c".into(), "move".into(), "/y".into(),
                ready.display().to_string(), health.display().to_string(),
            ]
        } else {
            vec!["-c".into(), format!("echo ok > '{}'", health.display())]
        };
        assert_eq!(swap(&target, &args, &health, Duration::from_secs(20)), Ok(()));
        assert!(!new.exists());
        assert_ne!(std::fs::read(&target).unwrap(), b"old");
        assert_eq!(std::fs::read(with_suffix(&target, ".old")).unwrap(), b"old");
        assert!(!health.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn swap_rolls_back_a_program_that_fails() {
        let dir = scratch("failing");
        let Some(target) = program(&dir, "drig.exe") else { return };
        std::fs::write(&target, b"old").unwrap();
        assert!(program(&dir, "drig.exe.download").is_some());
        let health = dir.join("health");
        // Exits without a health report.
        let args: Vec<String> = if cfg!(windows) {
            vec!["/c".into(), "exit 3".into()]
        } else {
            vec!["-c".into(), "exit 3".into()]
        };
        let result = swap(&target, &args, &health, Duration::from_secs(20));
        assert!(result.as_ref().is_err_and(|e| e.contains("exited")), "{result:?}");
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        assert!(with_suffix(&target, ".failed").is_file());
        assert!(!with_suffix(&target, ".old").exists());
        // No download: refused before anything moves.
        assert!(swap(&target, &args, &health, Duration::from_secs(1)).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn swap_rolls_back_a_program_that_hangs() {
        let dir = scratch("hanging");
        let Some(target) = program(&dir, "drig.exe") else { return };
        std::fs::write(&target, b"old").unwrap();
        assert!(program(&dir, "drig.exe.download").is_some());
        let health = dir.join("health");
        let args: Vec<String> = if cfg!(windows) {
            vec!["/c".into(), "ping -n 30 127.0.0.1 >nul".into()]
        } else {
            vec!["-c".into(), "sleep 30".into()]
        };
        let result = swap(&target, &args, &health, Duration::from_secs(1));
        assert!(result.as_ref().is_err_and(|e| e.contains("in time")), "{result:?}");
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
