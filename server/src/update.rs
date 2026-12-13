//! A szerver frissítése a GitHub-kiadásokból (a webes admin „Frissítés” oldala).
//!
//! - Keresés: a `server-vX.Y.Z` címkéjű kiadások közül a legújabb (piszkozat és előzetes kiadás
//!   nélkül). Egy óráig gyorsítótárazva; a háttérben induláskor (egy perc múlva) és 12 óránként.
//! - Bináris (Windows, Linux x86-64): letölti a csomagot és a `.sha256`-ot (csak a kiadás
//!   `releases/download/` címeiről), ellenőrzi, kicsomagolja az adatmappába (`frissites/<verzió>`),
//!   kicseréli a futó programot (és a mellette lévő `web` mappát, ha onnan szolgál ki), majd
//!   újraindul: Linuxon ugyanabban a folyamatban (`exec`, így a systemd és a Docker is ugyanazt a
//!   folyamatot látja), Windowson új folyamatot indít és kilép.
//! - Docker: a `vela-server frissito` segédtároló cseréli a szerver tárolóját ([`crate::frissito`]);
//!   ha nincs beállítva, a felület a kézi parancsot mutatja.
//!
//! A kiadások csomagneveire és a `.sha256` alakjára (`<hex> *<név>`) épül: lásd `docs/kiadas.md`.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::watch;
use utoipa::ToSchema;

/// A kiadásokat adó GitHub-tároló (`VELA_UPDATE_REPO`).
pub const DEFAULT_REPO: &str = "AdamZ11/Vela";
pub const GITHUB_API: &str = "https://api.github.com";
pub const GITHUB: &str = "https://github.com";
/// A szerver Docker-képe (a címke a verzió, illetve `latest`).
pub const IMAGE: &str = "ghcr.io/adamz11/vela-server";
/// A kézi frissítés parancsa Dockerben (a compose mappájában).
pub const DOCKER_COMMAND: &str = "docker compose pull server && docker compose up -d";
/// A szervercsomagok címkéjének eleje.
pub const TAG_PREFIX: &str = "server-v";

const CACHE_FOR: Duration = Duration::from_secs(3600);
const FIRST_CHECK: Duration = Duration::from_secs(60);
const CHECK_EVERY: Duration = Duration::from_secs(12 * 3600);
/// A „Keresés most” gomb se kérdezze a GitHubot sűrűbben (óránként 60 kérés a korlát).
const MIN_FORCED_GAP: Duration = Duration::from_secs(10);
const MAX_PACKAGE: u64 = 300 * 1024 * 1024;
const USER_AGENT: &str = concat!("Vela-szerver/", env!("CARGO_PKG_VERSION"));

#[cfg(windows)]
pub const EXE_NAME: &str = "vela-server.exe";
#[cfg(not(windows))]
pub const EXE_NAME: &str = "vela-server";

/// Hogyan frissülhet ez a szerver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Letölti és kicseréli a saját programját, majd újraindul.
    Binary,
    /// Dockerben fut, a frissítő segédtároló cseréli a képet.
    Docker,
    /// Dockerben fut, segédtároló nélkül: a gépen kell frissíteni (`command`).
    DockerManual,
    /// Ehhez a rendszerhez nincs kész csomag.
    Unsupported,
    /// `VELA_UPDATE=ki`: nem is keres.
    Disabled,
}

/// A frissítés állapota.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Idle,
    Checking,
    Available,
    Downloading,
    Verifying,
    Installing,
    Restarting,
    Error,
}

impl Phase {
    fn busy(self) -> bool {
        matches!(self, Self::Downloading | Self::Verifying | Self::Installing | Self::Restarting)
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct UpdateStatus {
    pub phase: Phase,
    /// A letöltés állása (0–100).
    pub percent: Option<u8>,
    /// Magyar nyelvű leírás (hibánál az ok).
    pub message: Option<String>,
}

/// A Docker-frissítő segédtároló utolsó munkája.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HelperState {
    /// `tetlen` | `fut` | `kesz` | `hiba`
    pub state: String,
    pub message: Option<String>,
    /// A telepítendő verzió.
    pub version: Option<String>,
    pub at: Option<DateTime<Utc>>,
}

/// A frissítés oldal adatai.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    /// A futó verzió.
    pub current: String,
    /// A legújabb szerverkiadás verziója (ha már sikerült megnézni).
    pub latest: Option<String>,
    pub update_available: bool,
    /// A legújabb kiadás jegyzete (Markdown).
    pub notes: Option<String>,
    pub published_at: Option<DateTime<Utc>>,
    /// A kiadás oldala a GitHubon.
    pub release_url: Option<String>,
    /// Mikor nézte meg utoljára.
    pub checked_at: Option<DateTime<Utc>>,
    /// Az utolsó keresés hibája.
    pub check_error: Option<String>,
    pub mode: Mode,
    /// Megjegyzés a módhoz (pl. miért nem cseréli a webes felületet).
    pub mode_note: Option<String>,
    pub status: UpdateStatus,
    /// Dockerben, segédtároló nélkül: a kézi frissítés parancsa.
    pub command: Option<String>,
    /// Docker-módban a segédtároló utolsó munkája, ha elérhető.
    pub helper: Option<HelperState>,
}

// --- Verziók és kiadások ---

/// `X.Y.Z` és egy esetleges előzetes jelölés (`-rc.1`); az előzetes a kiadás előtt áll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    core: [u64; 3],
    pre: Option<String>,
}

impl Version {
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        let end = s.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(s.len());
        let (core, rest) = s.split_at(end);
        let nums: Vec<u64> = core.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
        let core: [u64; 3] = nums.try_into().ok()?;
        let rest = rest.split('+').next().unwrap_or_default();
        let pre = rest.strip_prefix('-').unwrap_or(rest);
        Some(Self { core, pre: (!pre.is_empty()).then(|| pre.to_owned()) })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.core.cmp(&other.core).then_with(|| match (&self.pre, &other.pre) {
            (None, None) => std::cmp::Ordering::Equal,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (Some(_), None) => std::cmp::Ordering::Less,
            (Some(a), Some(b)) => a.cmp(b),
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Újabb-e `candidate`, mint `current` (ha valamelyik nem értelmezhető: nem).
pub fn is_newer(candidate: &str, current: &str) -> bool {
    matches!((Version::parse(candidate), Version::parse(current)), (Some(a), Some(b)) if a > b)
}

#[derive(Debug, Clone, Deserialize)]
pub struct GhAsset {
    pub name: String,
    pub browser_download_url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GhRelease {
    pub tag_name: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub published_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub html_url: Option<String>,
    #[serde(default)]
    pub assets: Vec<GhAsset>,
}

/// Egy szerverkiadás.
#[derive(Debug, Clone)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub published_at: Option<DateTime<Utc>>,
    pub url: Option<String>,
    pub assets: Vec<GhAsset>,
}

/// A legújabb szerverkiadás: `server-vX.Y.Z…` címke, se piszkozat, se előzetes kiadás. A Windows-
/// és az Android-app kiadásai (`windows-v…`, `android-v…`) kimaradnak.
pub fn latest_release(list: Vec<GhRelease>) -> Option<Release> {
    list.into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|r| {
            let version = r.tag_name.strip_prefix(TAG_PREFIX)?.to_owned();
            let parsed = Version::parse(&version)?;
            Some((parsed, Release { version, notes: r.body.unwrap_or_default(), published_at: r.published_at, url: r.html_url, assets: r.assets }))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, r)| r)
}

/// Ennek a rendszernek a csomagja (`vela-server-X.Y.Z-windows-x64.zip`, `…-linux-x64.tar.gz`).
pub fn asset_name(version: &str) -> Option<String> {
    let platform = if cfg!(all(windows, target_arch = "x86_64")) {
        "windows-x64.zip"
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        "linux-x64.tar.gz"
    } else {
        return None;
    };
    Some(format!("vela-server-{version}-{platform}"))
}

/// Csak a kiadás saját letöltési címe jó: `<base>/<tároló>/releases/download/…`.
pub fn valid_asset_url(url: &str, base: &str, repo: &str) -> bool {
    let prefix = format!("{}/{}/releases/download/", base.trim_end_matches('/'), repo).to_ascii_lowercase();
    url.to_ascii_lowercase().starts_with(&prefix)
        && url.len() > prefix.len()
        && !url.contains("..")
        && !url.contains(['?', '#', '\\', ' ', '@'])
        && !url.chars().any(char::is_control)
}

/// A `.sha256` fájl sora: `<64 hex> *<név>` (vagy két szóközzel, vagy csak a hash).
pub fn parse_sha256(text: &str, name: &str) -> Option<[u8; 32]> {
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}').trim();
        let mut parts = line.splitn(2, char::is_whitespace);
        let Some(hex) = parts.next() else { continue };
        let file = parts.next().map(|f| f.trim().trim_start_matches('*').trim());
        if file.is_some_and(|f| !f.is_empty() && f != name) {
            continue;
        }
        if let Some(hash) = decode_hex(hex) {
            return Some(hash);
        }
    }
    None
}

fn decode_hex(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256_file(path: &Path) -> io::Result<[u8; 32]> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().into())
}

// --- Kicsomagolás és csere ---

fn invalid(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

/// A csomag kibontása `dest`-be (`.zip` vagy `.tar.gz`); a mappán kívülre mutató útvonalat és a
/// hivatkozásokat (symlink) nem bontja ki.
pub fn extract(archive: &Path, dest: &Path) -> io::Result<()> {
    let name = archive.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    fs::create_dir_all(dest)?;
    if name.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(File::open(archive)?).map_err(|e| invalid(format!("hibás zip: {e}")))?;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(|e| invalid(format!("hibás zip: {e}")))?;
            if entry.is_symlink() {
                continue;
            }
            let rel = entry.enclosed_name().ok_or_else(|| invalid(format!("a csomagban a mappán kívülre mutató útvonal van: {}", entry.name_raw().escape_ascii())))?;
            let out = dest.join(rel);
            if entry.is_dir() {
                fs::create_dir_all(&out)?;
                continue;
            }
            if let Some(parent) = out.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut file = File::create(&out)?;
            io::copy(&mut entry, &mut file)?;
            #[cfg(unix)]
            if let Some(mode) = entry.unix_mode() {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&out, fs::Permissions::from_mode(mode & 0o777))?;
            }
        }
        Ok(())
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(File::open(archive)?));
        for entry in tar.entries()? {
            let mut entry = entry?;
            let kind = entry.header().entry_type();
            if !(kind.is_file() || kind.is_dir()) {
                continue;
            }
            if !entry.unpack_in(dest)? {
                return Err(invalid("a csomagban a mappán kívülre mutató útvonal van"));
            }
        }
        Ok(())
    } else {
        Err(invalid(format!("ismeretlen csomagformátum: {name}")))
    }
}

/// A kibontott csomag gyökere: `vela-server-X.Y.Z/` (vagy maga a mappa), benne a programmal.
pub fn package_root(dest: &Path, version: &str) -> io::Result<PathBuf> {
    [dest.join(format!("vela-server-{version}")), dest.to_path_buf()]
        .into_iter()
        .find(|dir| dir.join(EXE_NAME).is_file())
        .ok_or_else(|| invalid(format!("a csomagban nincs {EXE_NAME}")))
}

/// Mit cserélt a telepítés.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Installed {
    pub web_updated: bool,
}

fn sibling(path: &Path, suffix: &str) -> io::Result<PathBuf> {
    let name = path.file_name().ok_or_else(|| invalid(format!("nincs fájlnév: {}", path.display())))?;
    let mut name = name.to_os_string();
    name.push(suffix);
    Ok(path.with_file_name(name))
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    for entry in walkdir::WalkDir::new(from) {
        let entry = entry.map_err(io::Error::other)?;
        let rel = entry.path().strip_prefix(from).map_err(io::Error::other)?;
        let out = to.join(rel);
        if entry.file_type().is_dir() {
            fs::create_dir_all(&out)?;
        } else if entry.file_type().is_file() {
            fs::copy(entry.path(), &out)?;
        }
    }
    Ok(())
}

/// A `target` mappa cseréje `new` tartalmára; a régi `<név>.regi` néven marad (visszaállításhoz).
fn swap_dir(new: &Path, target: &Path) -> io::Result<PathBuf> {
    let staged = sibling(target, ".uj")?;
    let backup = sibling(target, ".regi")?;
    if staged.exists() {
        fs::remove_dir_all(&staged)?;
    }
    copy_dir(new, &staged)?;
    if backup.exists() {
        fs::remove_dir_all(&backup)?;
    }
    if target.exists()
        && let Err(e) = fs::rename(target, &backup)
    {
        let _ = fs::remove_dir_all(&staged);
        return Err(e);
    }
    if let Err(e) = fs::rename(&staged, target) {
        let _ = fs::rename(&backup, target);
        let _ = fs::remove_dir_all(&staged);
        return Err(e);
    }
    Ok(backup)
}

fn restore_dir(target: &Path, backup: &Path) {
    let _ = fs::remove_dir_all(target);
    if let Err(e) = fs::rename(backup, target) {
        tracing::error!("a(z) {} visszaállítása nem sikerült: {e}", target.display());
    }
}

fn replace_exe(staged: &Path, exe: &Path) -> io::Result<()> {
    if cfg!(windows) {
        // A futó program nem írható felül, de átnevezhető.
        let backup = sibling(exe, ".regi")?;
        if backup.exists() {
            fs::remove_file(&backup)?;
        }
        fs::rename(exe, &backup)?;
        if let Err(e) = fs::rename(staged, exe) {
            let _ = fs::rename(&backup, exe);
            return Err(e);
        }
        Ok(())
    } else {
        // A futó folyamat a régi fájlt (inode) tartja meg; az átnevezés atomi.
        fs::rename(staged, exe)
    }
}

/// A kibontott csomag (`root`) telepítése: a program cseréje, és ha `web` meg van adva, a webes
/// felület mappájáé. Hiba esetén visszaállít.
pub fn install(root: &Path, exe: &Path, web: Option<&Path>) -> io::Result<Installed> {
    let new_exe = root.join(EXE_NAME);
    if !new_exe.is_file() {
        return Err(invalid(format!("a csomagban nincs {EXE_NAME}")));
    }
    // A program mellé másolja (az adatmappa más lemezen is lehet, oda nem lehet átnevezni).
    let staged = sibling(exe, ".uj")?;
    let _ = fs::remove_file(&staged);
    fs::copy(&new_exe, &staged)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))?;
    }
    let mut web_backup = None;
    if let Some(web) = web
        && root.join("web").join("index.html").is_file()
    {
        match swap_dir(&root.join("web"), web) {
            Ok(backup) => web_backup = Some((web, backup)),
            Err(e) => {
                let _ = fs::remove_file(&staged);
                return Err(e);
            }
        }
    }
    if let Err(e) = replace_exe(&staged, exe) {
        let _ = fs::remove_file(&staged);
        if let Some((web, backup)) = &web_backup {
            restore_dir(web, backup);
        }
        return Err(e);
    }
    Ok(Installed { web_updated: web_backup.is_some() })
}

/// Induláskor: az előző frissítés maradékai (`*.regi`, `*.uj`, `frissites/`) törlése. Windowson a
/// régi program még kiléphet éppen, ezért a háttérben néhányszor újrapróbálja.
pub fn cleanup(exe: Option<&Path>, web: Option<&Path>, data_dir: &Path) {
    let mut files = Vec::new();
    let mut dirs = vec![data_dir.join("frissites")];
    if let Some(exe) = exe {
        files.extend([sibling(exe, ".regi"), sibling(exe, ".uj")].into_iter().flatten());
    }
    if let Some(web) = web {
        dirs.extend([sibling(web, ".regi"), sibling(web, ".uj")].into_iter().flatten());
    }
    files.retain(|f| f.exists());
    dirs.retain(|d| d.exists());
    if files.is_empty() && dirs.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        for attempt in 0..10 {
            files.retain(|f| fs::remove_file(f).is_err() && f.exists());
            dirs.retain(|d| fs::remove_dir_all(d).is_err() && d.exists());
            if files.is_empty() && dirs.is_empty() {
                if attempt == 0 {
                    tracing::info!("az előző frissítés maradékai törölve");
                }
                return;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        for path in files.iter().chain(&dirs) {
            tracing::warn!("nem sikerült törölni: {}", path.display());
        }
    });
}

/// Az új program indítása ugyanazokkal az argumentumokkal, környezettel és munkamappával. Linuxon
/// a folyamat helyére lép (`exec`; csak hiba esetén tér vissza), Windowson új folyamat indul, és a
/// hívónak ki kell lépnie.
pub fn relaunch(exe: &Path) -> io::Result<()> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(std::process::Command::new(exe).args(args).exec())
    }
    #[cfg(not(unix))]
    {
        std::process::Command::new(exe).args(args).spawn().map(|_| ())
    }
}

/// Konténerben fut-e (Docker, Podman, Kubernetes).
pub fn in_container() -> bool {
    if cfg!(not(unix)) {
        return false;
    }
    if Path::new("/.dockerenv").exists() || Path::new("/run/.containerenv").exists() {
        return true;
    }
    fs::read_to_string("/proc/1/cgroup").is_ok_and(|c| ["docker", "containerd", "kubepods", "libpod"].iter().any(|k| c.contains(k)))
}

// --- A frissítő ---

/// A frissítő beállításai.
#[derive(Debug, Clone)]
pub struct UpdaterConfig {
    /// `VELA_UPDATE`: `ki` esetén nem is keres.
    pub enabled: bool,
    /// `VELA_UPDATE_REPO`, pl. `AdamZ11/Vela`.
    pub repo: String,
    /// A GitHub API címe (a tesztekben egy helyi utánzat).
    pub api_base: String,
    /// A letöltések címe (`https://github.com`); csak az ez alatti `releases/download/` jó.
    pub download_base: String,
    /// `VELA_UPDATER_URL`: a Docker-frissítő segédtároló.
    pub helper_url: Option<String>,
    /// `VELA_UPDATER_TOKEN`: a segédtároló közös titka.
    pub helper_token: Option<String>,
    pub data_dir: PathBuf,
    /// `VELA_WEB_DIR`; csak akkor cseréli, ha a program melletti `web` mappa.
    pub web_dir: Option<PathBuf>,
    /// A futó verzió.
    pub current: String,
    /// A futó program (induláskor megjegyezve: Linuxon a csere után a `/proc/self/exe` már a
    /// törölt fájlra mutat).
    pub exe: Option<PathBuf>,
    /// Konténerben fut-e; `None`: felismeri.
    pub container: Option<bool>,
}

impl Default for UpdaterConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            repo: DEFAULT_REPO.into(),
            api_base: GITHUB_API.into(),
            download_base: GITHUB.into(),
            helper_url: None,
            helper_token: None,
            data_dir: PathBuf::from("data"),
            web_dir: None,
            current: env!("CARGO_PKG_VERSION").into(),
            exe: None,
            container: None,
        }
    }
}

#[derive(Debug)]
struct State {
    release: Option<Release>,
    checked: Option<Instant>,
    checked_at: Option<DateTime<Utc>>,
    check_error: Option<String>,
    checking: bool,
    phase: Phase,
    percent: Option<u8>,
    message: Option<String>,
}

pub struct Updater {
    cfg: UpdaterConfig,
    mode: Mode,
    note: Option<String>,
    /// A webes felület mappája, ha a frissítés azt is cseréli.
    web_target: Option<PathBuf>,
    agent: ureq::Agent,
    state: Mutex<State>,
    check_lock: tokio::sync::Mutex<()>,
    restart: watch::Sender<bool>,
}

impl std::fmt::Debug for Updater {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Updater").field("mode", &self.mode).field("repo", &self.cfg.repo).finish_non_exhaustive()
    }
}

impl Default for Updater {
    fn default() -> Self {
        Self::new(UpdaterConfig::default())
    }
}

/// A webes felület akkor cserélhető, ha a program melletti `web` mappa.
fn managed_web(exe: Option<&Path>, web: Option<&Path>) -> Option<PathBuf> {
    let (exe, web) = (exe?, web?);
    let next_to_exe = exe.parent()?.join("web");
    let same = match (fs::canonicalize(&next_to_exe), fs::canonicalize(web)) {
        (Ok(a), Ok(b)) => a == b,
        _ => next_to_exe == web,
    };
    same.then_some(next_to_exe)
}

pub fn http_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(600)))
        .user_agent(USER_AGENT)
        .http_status_as_error(false)
        .build()
        .into()
}

impl Updater {
    pub fn new(cfg: UpdaterConfig) -> Self {
        let web_target = managed_web(cfg.exe.as_deref(), cfg.web_dir.as_deref());
        let container = cfg.container.unwrap_or_else(in_container);
        let has_helper = cfg.helper_url.is_some() && cfg.helper_token.is_some();
        let (mode, note) = if !cfg.enabled {
            (Mode::Disabled, Some("A frissítések keresése ki van kapcsolva (VELA_UPDATE=ki).".to_owned()))
        } else if container && has_helper {
            (Mode::Docker, None)
        } else if container {
            (Mode::DockerManual, Some("A frissítő segédtároló nincs beállítva (VELA_UPDATER_URL és VELA_UPDATER_TOKEN).".to_owned()))
        } else if asset_name("0.0.0").is_none() {
            (Mode::Unsupported, Some("Ehhez a rendszerhez nincs kész szervercsomag (csak Windows és Linux, x86-64).".to_owned()))
        } else if cfg.exe.is_none() {
            (Mode::Unsupported, Some("A futó program helye nem állapítható meg.".to_owned()))
        } else if cfg.web_dir.is_some() && web_target.is_none() {
            (Mode::Binary, Some("A webes admin (VELA_WEB_DIR) nem a szerver melletti web mappából jön, ezért a frissítés nem cseréli: azt kézzel kell frissíteni.".to_owned()))
        } else {
            (Mode::Binary, None)
        };
        let (restart, _) = watch::channel(false);
        Self {
            cfg,
            mode,
            note,
            web_target,
            agent: http_agent(),
            state: Mutex::new(State {
                release: None,
                checked: None,
                checked_at: None,
                check_error: None,
                checking: false,
                phase: Phase::Idle,
                percent: None,
                message: None,
            }),
            check_lock: tokio::sync::Mutex::new(()),
            restart,
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// A futó program (az újraindításhoz).
    pub fn exe(&self) -> Option<&Path> {
        self.cfg.exe.as_deref()
    }

    /// A cserélhető webes mappa (a takarításhoz).
    pub fn web_target(&self) -> Option<&Path> {
        self.web_target.as_deref()
    }

    /// Jelez, ha a frissítés kész, és a szervernek újra kell indulnia.
    pub fn restart_signal(&self) -> watch::Receiver<bool> {
        self.restart.subscribe()
    }

    pub fn restart_requested(&self) -> bool {
        *self.restart.borrow()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn set_phase(&self, phase: Phase, percent: Option<u8>, message: Option<String>) {
        let mut st = self.lock();
        st.phase = phase;
        st.percent = percent;
        st.message = message;
    }

    /// Háttérben: egy perc múlva, aztán 12 óránként megnézi a legújabb kiadást.
    pub async fn run_background(self: Arc<Self>) {
        if self.mode == Mode::Disabled {
            return;
        }
        tokio::time::sleep(FIRST_CHECK).await;
        loop {
            match self.check(false).await {
                Ok(()) => {
                    let st = self.lock();
                    if let Some(r) = st.release.as_ref().filter(|r| is_newer(&r.version, &self.cfg.current)) {
                        tracing::info!("új szerververzió érhető el: {} (fut: {}); a webes admin Frissítés oldalán telepíthető", r.version, self.cfg.current);
                    }
                }
                Err(e) => tracing::warn!("a frissítések keresése nem sikerült: {e}"),
            }
            tokio::time::sleep(CHECK_EVERY).await;
        }
    }

    /// A legújabb kiadás megnézése (`force` nélkül egy óráig a korábbi eredményt adja).
    pub async fn check(self: &Arc<Self>, force: bool) -> Result<(), String> {
        if self.mode == Mode::Disabled {
            return Ok(());
        }
        let _guard = self.check_lock.lock().await;
        {
            let mut st = self.lock();
            if let Some(at) = st.checked {
                let age = at.elapsed();
                if age < if force { MIN_FORCED_GAP } else { CACHE_FOR } {
                    return Ok(());
                }
            }
            st.checking = true;
        }
        let this = self.clone();
        let result = tokio::task::spawn_blocking(move || this.fetch_latest()).await.unwrap_or_else(|e| Err(format!("belső hiba: {e}")));
        let mut st = self.lock();
        st.checking = false;
        st.checked = Some(Instant::now());
        st.checked_at = Some(Utc::now());
        match result {
            Ok(release) => {
                st.release = release;
                st.check_error = None;
                Ok(())
            }
            Err(e) => {
                st.check_error = Some(e.clone());
                Err(e)
            }
        }
    }

    fn fetch_latest(&self) -> Result<Option<Release>, String> {
        let url = format!("{}/repos/{}/releases?per_page=30", self.cfg.api_base.trim_end_matches('/'), self.cfg.repo);
        let mut res = self
            .agent
            .get(&url)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .call()
            .map_err(|e| format!("A GitHub nem érhető el: {e}"))?;
        match res.status().as_u16() {
            200 => {}
            403 | 429 => return Err("A GitHub átmenetileg korlátozza a kéréseket; próbáld újra később.".into()),
            404 => return Err(format!("Nincs ilyen GitHub-tároló: {}", self.cfg.repo)),
            code => return Err(format!("A GitHub hibát adott (HTTP {code}).")),
        }
        let text = res.body_mut().with_config().limit(16 * 1024 * 1024).read_to_string().map_err(|e| format!("A GitHub válasza nem olvasható: {e}"))?;
        let list: Vec<GhRelease> = serde_json::from_str(&text).map_err(|e| format!("Váratlan válasz a GitHubtól: {e}"))?;
        Ok(latest_release(list))
    }

    /// A frissítés oldal adatai (ha egy óránál régebbi, előbb megnézi a legújabb kiadást).
    pub async fn info(self: &Arc<Self>) -> UpdateInfo {
        let _ = self.check(false).await;
        let helper = if self.mode == Mode::Docker { self.helper_state().await } else { None };
        let st = self.lock();
        let release = st.release.as_ref();
        let newer = release.filter(|r| is_newer(&r.version, &self.cfg.current));
        let phase = match st.phase {
            Phase::Idle | Phase::Available if st.checking => Phase::Checking,
            Phase::Idle | Phase::Available if newer.is_some() && self.mode != Mode::Disabled => Phase::Available,
            Phase::Available => Phase::Idle,
            p => p,
        };
        UpdateInfo {
            current: self.cfg.current.clone(),
            latest: release.map(|r| r.version.clone()),
            update_available: newer.is_some(),
            notes: release.map(|r| r.notes.clone()),
            published_at: release.and_then(|r| r.published_at),
            release_url: release.and_then(|r| r.url.clone()),
            checked_at: st.checked_at,
            check_error: st.check_error.clone(),
            mode: self.mode,
            mode_note: self.note.clone(),
            status: UpdateStatus { phase, percent: st.percent, message: st.message.clone() },
            command: (self.mode == Mode::DockerManual).then(|| DOCKER_COMMAND.to_owned()),
            helper,
        }
    }

    /// A segédtároló utolsó munkája (2 mp-en belül, különben semmi).
    async fn helper_state(&self) -> Option<HelperState> {
        #[derive(Deserialize)]
        struct Raw {
            allapot: String,
            uzenet: Option<String>,
            cimke: Option<String>,
            ido: Option<DateTime<Utc>>,
        }
        let url = format!("{}/allapot", self.cfg.helper_url.as_deref()?.trim_end_matches('/'));
        let auth = format!("Bearer {}", self.cfg.helper_token.as_deref()?);
        let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(2))).http_status_as_error(false).build().into();
        let raw = tokio::task::spawn_blocking(move || -> Option<Raw> {
            let mut res = agent.get(&url).header("Authorization", &auth).call().ok()?;
            (res.status() == 200).then(|| res.body_mut().read_to_string().ok().and_then(|t| serde_json::from_str::<Raw>(&t).ok())).flatten()
        })
        .await
        .ok()??;
        Some(HelperState { state: raw.allapot, message: raw.uzenet, version: raw.cimke, at: raw.ido })
    }

    /// A frissítés indítása a legújabb verzióra; a válasz a cél verzió. A munka a háttérben fut.
    pub fn start(self: &Arc<Self>) -> Result<String, String> {
        let release = {
            let mut st = self.lock();
            if st.phase.busy() {
                return Err("Már folyamatban van egy frissítés.".into());
            }
            let Some(release) = st.release.clone().filter(|r| is_newer(&r.version, &self.cfg.current)) else {
                return Err("Nincs újabb verzió.".into());
            };
            match self.mode {
                Mode::Binary => {
                    if let Some(exe) = &self.cfg.exe {
                        check_writable(exe.parent().unwrap_or(Path::new(".")))?;
                    }
                    if asset_name(&release.version).is_none_or(|name| !release.assets.iter().any(|a| a.name == name)) {
                        return Err(format!("A {} kiadásban nincs ehhez a rendszerhez való csomag.", release.version));
                    }
                    st.phase = Phase::Downloading;
                    st.percent = Some(0);
                }
                Mode::Docker => {
                    st.phase = Phase::Installing;
                    st.percent = None;
                }
                Mode::DockerManual => {
                    return Err(format!("A frissítő segédtároló nincs beállítva; a gépen, a compose mappájában: {DOCKER_COMMAND}"));
                }
                Mode::Unsupported | Mode::Disabled => {
                    return Err(self.note.clone().unwrap_or_else(|| "Itt a frissítés nem támogatott.".into()));
                }
            }
            st.message = None;
            release
        };
        let version = release.version.clone();
        tracing::info!("frissítés indul: {} → {version}", self.cfg.current);
        let this = self.clone();
        tokio::spawn(async move {
            let result = match this.mode {
                Mode::Docker => this.clone().run_docker(version).await,
                _ => {
                    let job = this.clone();
                    tokio::task::spawn_blocking(move || job.run_binary(&release)).await.unwrap_or_else(|e| Err(format!("belső hiba: {e}")))
                }
            };
            if let Err(e) = result {
                tracing::error!("a frissítés nem sikerült: {e}");
                this.set_phase(Phase::Error, None, Some(e));
            }
        });
        Ok(self.lock().release.as_ref().map(|r| r.version.clone()).unwrap_or_default())
    }

    fn run_binary(self: &Arc<Self>, release: &Release) -> Result<(), String> {
        let exe = self.cfg.exe.clone().ok_or("A futó program helye nem állapítható meg.")?;
        let dir = self.cfg.data_dir.join("frissites").join(&release.version);
        let installed = download_and_install(&self.agent, &self.cfg, release, &dir, &exe, self.web_target.as_deref(), &mut |phase, percent| {
            self.set_phase(phase, percent, None);
        })?;
        let message = match (self.web_target.is_some(), installed.web_updated, &self.cfg.web_dir) {
            (_, true, _) | (_, false, None) => format!("A {} telepítve; a szerver újraindul.", release.version),
            (false, false, Some(_)) => format!("A {} telepítve; a szerver újraindul. A webes admin mappáját (VELA_WEB_DIR) kézzel kell frissíteni.", release.version),
            (true, false, Some(_)) => format!("A {} telepítve; a szerver újraindul (a csomagban nem volt webes felület).", release.version),
        };
        tracing::info!("{message}");
        self.set_phase(Phase::Restarting, None, Some(message));
        // Egy pillanat, hogy a felület még lássa az „újraindul” állapotot.
        std::thread::sleep(Duration::from_millis(1500));
        let _ = self.restart.send(true);
        Ok(())
    }

    async fn run_docker(self: Arc<Self>, version: String) -> Result<(), String> {
        let base = self.cfg.helper_url.clone().ok_or("nincs VELA_UPDATER_URL")?;
        let token = self.cfg.helper_token.clone().ok_or("nincs VELA_UPDATER_TOKEN")?;
        let url = format!("{}/frissites", base.trim_end_matches('/'));
        let agent = self.agent.clone();
        let body = serde_json::json!({ "kep": IMAGE, "cimke": version });
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            let mut res = agent
                .post(&url)
                .header("Authorization", &format!("Bearer {token}"))
                .header("Content-Type", "application/json")
                .send(body.to_string())
                .map_err(|e| format!("A frissítő segédtároló nem érhető el ({base}): {e}"))?;
            match res.status().as_u16() {
                200 | 202 => Ok(()),
                401 => Err("A frissítő segédtároló elutasította a kérést: a VELA_UPDATER_TOKEN nem egyezik.".into()),
                code => {
                    let text = res.body_mut().with_config().limit(64 * 1024).read_to_string().unwrap_or_default();
                    let msg = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| v["uzenet"].as_str().map(str::to_owned)).unwrap_or(text);
                    Err(format!("A frissítő segédtároló hibát adott (HTTP {code}): {msg}"))
                }
            }
        })
        .await
        .unwrap_or_else(|e| Err(format!("belső hiba: {e}")))?;
        self.set_phase(
            Phase::Restarting,
            None,
            Some(format!("A frissítő segédtároló letölti a {version} képet, és lecseréli a szerver tárolóját; a szerver rövid időre leáll.")),
        );
        Ok(())
    }
}

fn check_writable(dir: &Path) -> Result<(), String> {
    let probe = dir.join(".vela-irasproba");
    match File::create(&probe).and_then(|mut f| f.write_all(b"ok")) {
        Ok(()) => {
            let _ = fs::remove_file(&probe);
            Ok(())
        }
        Err(e) => Err(format!(
            "A szerver mappája nem írható ({}: {e}); a frissítéshez a szervert futtató felhasználónak írnia kell a mappát.",
            dir.display()
        )),
    }
}

/// Letöltés egy fájlba; a `progress` a letöltött és a teljes méretet kapja.
fn download(agent: &ureq::Agent, url: &str, dest: &Path, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<(), String> {
    let mut res = agent.get(url).call().map_err(|e| format!("A letöltés nem sikerült: {e}"))?;
    if res.status() != 200 {
        return Err(format!("A letöltés nem sikerült (HTTP {}): {url}", res.status().as_u16()));
    }
    let total = res.body().content_length();
    let mut reader = res.body_mut().with_config().limit(MAX_PACKAGE).reader();
    let mut file = File::create(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut done = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("A letöltés megszakadt: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| format!("{}: {e}", dest.display()))?;
        done += n as u64;
        progress(done, total);
    }
    file.flush().map_err(|e| format!("{}: {e}", dest.display()))?;
    Ok(())
}

/// A kiadás ennek a rendszernek való csomagjának letöltése `dir`-be, ellenőrzése, kibontása és
/// telepítése (a program és a webes mappa cseréje). Az újraindítás a hívó dolga.
pub fn download_and_install(
    agent: &ureq::Agent,
    cfg: &UpdaterConfig,
    release: &Release,
    dir: &Path,
    exe: &Path,
    web: Option<&Path>,
    progress: &mut dyn FnMut(Phase, Option<u8>),
) -> Result<Installed, String> {
    let name = asset_name(&release.version).ok_or("Ehhez a rendszerhez nincs kész szervercsomag.")?;
    let sum_name = format!("{name}.sha256");
    let find = |n: &str| release.assets.iter().find(|a| a.name == n).map(|a| a.browser_download_url.clone());
    let url = find(&name).ok_or_else(|| format!("A {} kiadásban nincs {name}.", release.version))?;
    let sum_url = find(&sum_name).ok_or_else(|| format!("A {} kiadásban nincs {sum_name}.", release.version))?;
    for u in [&url, &sum_url] {
        if !valid_asset_url(u, &cfg.download_base, &cfg.repo) {
            return Err(format!("Váratlan letöltési cím, nem töltöm le: {u}"));
        }
    }
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;

    let mut res = agent.get(&sum_url).call().map_err(|e| format!("Az ellenőrzőösszeg letöltése nem sikerült: {e}"))?;
    if res.status() != 200 {
        return Err(format!("Az ellenőrzőösszeg letöltése nem sikerült (HTTP {}).", res.status().as_u16()));
    }
    let sum_text = res.body_mut().with_config().limit(4096).read_to_string().map_err(|e| format!("Az ellenőrzőösszeg nem olvasható: {e}"))?;
    let expected = parse_sha256(&sum_text, &name).ok_or_else(|| format!("A {sum_name} nem a várt alakú (<sha256> *<név>)."))?;

    let archive = dir.join(&name);
    let mut last = None;
    download(agent, &url, &archive, &mut |done, total| {
        let percent = total.filter(|t| *t > 0).map(|t| (done.saturating_mul(100) / t).min(100) as u8);
        if percent != last {
            last = percent;
            progress(Phase::Downloading, percent);
        }
    })?;

    progress(Phase::Verifying, None);
    let actual = sha256_file(&archive).map_err(|e| format!("{}: {e}", archive.display()))?;
    if actual != expected {
        let _ = fs::remove_file(&archive);
        return Err(format!("Az ellenőrzőösszeg nem egyezik (várt: {}, kapott: {}); a csomagot nem telepítem.", hex(&expected), hex(&actual)));
    }

    progress(Phase::Installing, None);
    let unpacked = dir.join("kibontva");
    extract(&archive, &unpacked).map_err(|e| format!("A csomag kibontása nem sikerült: {e}"))?;
    let root = package_root(&unpacked, &release.version).map_err(|e| format!("Hibás csomag: {e}"))?;
    install(&root, exe, web).map_err(|e| format!("A telepítés nem sikerült (a régi verzió maradt): {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gh(tag: &str, draft: bool, prerelease: bool) -> GhRelease {
        GhRelease {
            tag_name: tag.into(),
            draft,
            prerelease,
            body: Some(format!("jegyzet {tag}")),
            published_at: None,
            html_url: None,
            assets: vec![],
        }
    }

    #[test]
    fn parses_and_compares_versions() {
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "1.0.0-rc.1"));
        assert!(!is_newer("1.0.0-rc.1", "1.0.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1", "0.0.9"));
        assert!(!is_newer("x.y.z", "0.1.0"));
        assert_eq!(Version::parse("1.2.3+build.5"), Version::parse("1.2.3"));
        assert!(Version::parse("1.2.3.4").is_none());
    }

    #[test]
    fn picks_newest_server_release() {
        let list = vec![
            gh("windows-v0.9.0", false, false),
            gh("android-v2.0.0", false, false),
            gh("server-v0.1.0", false, false),
            gh("server-v0.3.0", true, false),
            gh("server-v0.2.0-rc.1", false, true),
            gh("server-v0.1.2", false, false),
            gh("server-v0.1.10", false, false),
            gh("server-vabc", false, false),
        ];
        let r = latest_release(list).unwrap();
        assert_eq!(r.version, "0.1.10");
        assert_eq!(r.notes, "jegyzet server-v0.1.10");
        assert!(latest_release(vec![gh("windows-v1.0.0", false, false)]).is_none());
    }

    #[test]
    fn parses_sha256_lines() {
        let h = "2b1c29a04810bb95ef20e3bf83da4d3167127eb2cbdcfa93d2fe4e36ae1ea0eb";
        let name = "vela-server-0.1.0-linux-x64.tar.gz";
        let want = decode_hex(h).unwrap();
        assert_eq!(parse_sha256(&format!("{h} *{name}\n"), name), Some(want));
        assert_eq!(parse_sha256(&format!("\u{feff}{}  {name}\r\n", h.to_uppercase()), name), Some(want));
        assert_eq!(parse_sha256(h, name), Some(want));
        assert_eq!(parse_sha256(&format!("{h} *masik.zip\n"), name), None);
        assert_eq!(parse_sha256(&format!("{} *{name}", &h[..63]), name), None);
        assert_eq!(parse_sha256("", name), None);
    }

    #[test]
    fn validates_asset_urls() {
        let ok = "https://github.com/AdamZ11/Vela/releases/download/server-v0.1.1/vela-server-0.1.1-linux-x64.tar.gz";
        assert!(valid_asset_url(ok, GITHUB, "AdamZ11/Vela"));
        assert!(valid_asset_url(ok, "https://github.com/", "adamz11/vela"));
        for bad in [
            "http://github.com/AdamZ11/Vela/releases/download/x/y.zip",
            "https://github.com.evil.example/AdamZ11/Vela/releases/download/x/y.zip",
            "https://github.com/Masik/Vela/releases/download/x/y.zip",
            "https://github.com/AdamZ11/Vela/releases/download/",
            "https://github.com/AdamZ11/Vela/releases/download/../../x/y.zip",
            "https://github.com/AdamZ11/Vela/archive/x.zip",
            "https://github.com/AdamZ11/Vela/releases/download/x/y.zip?z=1",
        ] {
            assert!(!valid_asset_url(bad, GITHUB, "AdamZ11/Vela"), "{bad}");
        }
    }

    /// Egy kiadási csomag: `vela-server-<ver>/` alatt a program, a `web/` és az `OLVASS-EL.txt`.
    fn package(path: &Path, version: &str, exe: &[u8]) {
        let root = format!("vela-server-{version}");
        let files: Vec<(String, Vec<u8>)> = vec![
            (format!("{root}/{EXE_NAME}"), exe.to_vec()),
            (format!("{root}/web/index.html"), format!("<html>{version}</html>").into_bytes()),
            (format!("{root}/web/assets/app.js"), b"console.log(1)".to_vec()),
            (format!("{root}/OLVASS-EL.txt"), b"olvass el".to_vec()),
        ];
        let name = path.to_string_lossy();
        if name.ends_with(".zip") {
            let mut w = zip::ZipWriter::new(File::create(path).unwrap());
            let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for (n, data) in files {
                w.start_file(n, opts).unwrap();
                w.write_all(&data).unwrap();
            }
            w.finish().unwrap();
        } else {
            let gz = flate2::write::GzEncoder::new(File::create(path).unwrap(), flate2::Compression::default());
            let mut b = tar::Builder::new(gz);
            for (n, data) in files {
                let mut h = tar::Header::new_gnu();
                h.set_size(data.len() as u64);
                h.set_mode(0o755);
                h.set_cksum();
                b.append_data(&mut h, n, data.as_slice()).unwrap();
            }
            b.into_inner().unwrap().finish().unwrap();
        }
    }

    #[test]
    fn extracts_zip_and_tar_gz() {
        let tmp = tempfile::tempdir().unwrap();
        for name in ["csomag.zip", "csomag.tar.gz"] {
            let archive = tmp.path().join(name);
            package(&archive, "9.9.9", b"uj program");
            let dest = tmp.path().join(format!("{name}-ki"));
            extract(&archive, &dest).unwrap();
            let root = package_root(&dest, "9.9.9").unwrap();
            assert_eq!(fs::read(root.join(EXE_NAME)).unwrap(), b"uj program");
            assert_eq!(fs::read_to_string(root.join("web/index.html")).unwrap(), "<html>9.9.9</html>");
        }
        assert!(extract(&tmp.path().join("x.rar"), &tmp.path().join("x")).is_err());
    }

    #[test]
    fn rejects_paths_outside_the_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("rossz.zip");
        let mut w = zip::ZipWriter::new(File::create(&archive).unwrap());
        w.start_file("../kint.txt", zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(b"x").unwrap();
        w.finish().unwrap();
        assert!(extract(&archive, &tmp.path().join("ki")).is_err());
        assert!(!tmp.path().join("kint.txt").exists());
    }

    /// Egy „telepített” szerver: a program és mellette a `web` mappa.
    fn installed_server(dir: &Path) -> PathBuf {
        let exe = dir.join(EXE_NAME);
        fs::write(&exe, b"regi program").unwrap();
        fs::create_dir_all(dir.join("web")).unwrap();
        fs::write(dir.join("web/index.html"), "<html>regi</html>").unwrap();
        fs::write(dir.join("web/regi.js"), "x").unwrap();
        exe
    }

    #[test]
    fn installs_exe_and_web_and_cleans_up() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let exe = installed_server(&bin);
        let archive = tmp.path().join("csomag.zip");
        package(&archive, "9.9.9", b"uj program");
        let dest = tmp.path().join("ki");
        extract(&archive, &dest).unwrap();
        let root = package_root(&dest, "9.9.9").unwrap();

        let web = managed_web(Some(&exe), Some(&bin.join("web")));
        assert_eq!(web.as_deref(), Some(bin.join("web").as_path()));
        let done = install(&root, &exe, web.as_deref()).unwrap();
        assert!(done.web_updated);
        assert_eq!(fs::read(&exe).unwrap(), b"uj program");
        assert_eq!(fs::read_to_string(bin.join("web/index.html")).unwrap(), "<html>9.9.9</html>");
        assert!(bin.join("web/assets/app.js").is_file());
        assert!(!bin.join("web/regi.js").exists());
        assert!(bin.join("web.regi/regi.js").is_file());
        assert!(!sibling(&exe, ".uj").unwrap().exists());
        if cfg!(windows) {
            assert_eq!(fs::read(sibling(&exe, ".regi").unwrap()).unwrap(), b"regi program");
        }

        let data = tmp.path().join("adat");
        fs::create_dir_all(data.join("frissites/9.9.9")).unwrap();
        cleanup(Some(&exe), web.as_deref(), &data);
        let deadline = Instant::now() + Duration::from_secs(10);
        while (bin.join("web.regi").exists() || data.join("frissites").exists()) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!bin.join("web.regi").exists());
        assert!(!sibling(&exe, ".regi").unwrap().exists());
        assert!(!data.join("frissites").exists());
        assert!(exe.is_file() && bin.join("web/index.html").is_file());
    }

    #[test]
    fn leaves_a_foreign_web_dir_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = installed_server(tmp.path());
        fs::create_dir_all(tmp.path().join("masik")).unwrap();
        assert!(managed_web(Some(&exe), Some(&tmp.path().join("masik"))).is_none());
        let u = Updater::new(UpdaterConfig {
            enabled: true,
            exe: Some(exe.clone()),
            web_dir: Some(tmp.path().join("masik")),
            container: Some(false),
            ..Default::default()
        });
        if asset_name("0.0.0").is_some() {
            assert_eq!(u.mode(), Mode::Binary);
            assert!(u.note.as_deref().unwrap().contains("VELA_WEB_DIR"));
        }
    }

    #[test]
    fn detects_modes() {
        let mode = |cfg: UpdaterConfig| Updater::new(cfg).mode();
        assert_eq!(mode(UpdaterConfig::default()), Mode::Disabled);
        let base = UpdaterConfig { enabled: true, container: Some(true), ..Default::default() };
        assert_eq!(mode(base.clone()), Mode::DockerManual);
        assert_eq!(mode(UpdaterConfig { helper_url: Some("http://frissito:8090".into()), ..base.clone() }), Mode::DockerManual);
        assert_eq!(
            mode(UpdaterConfig { helper_url: Some("http://frissito:8090".into()), helper_token: Some("t".into()), ..base.clone() }),
            Mode::Docker
        );
        assert_eq!(mode(UpdaterConfig { container: Some(false), ..base }), Mode::Unsupported);
    }

    /// Egy helyi „GitHub”: a kiadások listája (a címét megkapja) és a csomagok.
    async fn fake_github(files: Vec<(String, Vec<u8>)>, releases: impl FnOnce(&str) -> serde_json::Value) -> String {
        use axum::extract::Path as AxPath;
        use axum::routing::get;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let releases = releases(&base);
        let files = Arc::new(files);
        let app = axum::Router::new()
            .route("/repos/{owner}/{repo}/releases", get(move || async move { axum::Json(releases) }))
            .route(
                "/{owner}/{repo}/releases/download/{tag}/{name}",
                get(move |AxPath((_, _, _, name)): AxPath<(String, String, String, String)>| {
                    let files = files.clone();
                    async move { files.iter().find(|(n, _)| *n == name).map(|(_, data)| data.clone()).ok_or(axum::http::StatusCode::NOT_FOUND) }
                }),
            );
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        base
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn checks_downloads_verifies_and_installs() {
        let Some(name) = asset_name("9.9.9") else { return };
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join(&name);
        package(&archive, "9.9.9", b"uj program");
        let data = fs::read(&archive).unwrap();
        let good = format!("{} *{name}\n", hex(&sha256_file(&archive).unwrap()));
        let bad = format!("{} *{name}\n", "0".repeat(64));

        // Először rossz ellenőrzőösszeggel: nem telepít, a régi program marad.
        for (sum, ok) in [(bad, false), (good, true)] {
            let files = vec![(name.clone(), data.clone()), (format!("{name}.sha256"), sum.into_bytes())];
            let base = fake_github(files, |base| {
                let url = |n: &str| format!("{base}/AdamZ11/Vela/releases/download/server-v9.9.9/{n}");
                serde_json::json!([
                    { "tag_name": "windows-v9.9.9", "assets": [] },
                    { "tag_name": "server-v9.9.9", "body": "## Újdonságok\n- minden", "published_at": "2026-12-13T12:00:00Z",
                      "assets": [ { "name": name, "browser_download_url": url(&name) },
                                  { "name": format!("{name}.sha256"), "browser_download_url": url(&format!("{name}.sha256")) } ] },
                    { "tag_name": "server-v0.0.1", "assets": [] }
                ])
            })
            .await;
            let bin = tmp.path().join(format!("bin-{ok}"));
            fs::create_dir_all(&bin).unwrap();
            let exe = installed_server(&bin);
            let updater = Arc::new(Updater::new(UpdaterConfig {
                enabled: true,
                api_base: base.clone(),
                download_base: base.clone(),
                data_dir: tmp.path().join(format!("adat-{ok}")),
                web_dir: Some(bin.join("web")),
                current: "0.1.0".into(),
                exe: Some(exe.clone()),
                container: Some(false),
                ..Default::default()
            }));
            let info = updater.info().await;
            assert_eq!(info.check_error, None);
            assert_eq!((info.latest.as_deref(), info.update_available), (Some("9.9.9"), true));
            assert_eq!(info.notes.as_deref(), Some("## Újdonságok\n- minden"));
            assert_eq!((info.status.phase, info.mode), (Phase::Available, Mode::Binary));

            let release = updater.lock().release.clone().unwrap();
            let mut phases = Vec::new();
            let dir = tmp.path().join(format!("letoltes-{ok}"));
            let result = download_and_install(&updater.agent, &updater.cfg, &release, &dir, &exe, updater.web_target(), &mut |p, _| {
                if phases.last() != Some(&p) {
                    phases.push(p);
                }
            });
            if ok {
                assert_eq!(result.unwrap(), Installed { web_updated: true });
                assert_eq!(phases, [Phase::Downloading, Phase::Verifying, Phase::Installing]);
                assert_eq!(fs::read(&exe).unwrap(), b"uj program");
                assert_eq!(fs::read_to_string(bin.join("web/index.html")).unwrap(), "<html>9.9.9</html>");
            } else {
                let err = result.unwrap_err();
                assert!(err.contains("ellenőrzőösszeg nem egyezik"), "{err}");
                assert_eq!(fs::read(&exe).unwrap(), b"regi program");
            }
        }
    }

    #[tokio::test]
    async fn refuses_foreign_download_urls() {
        let Some(name) = asset_name("9.9.9") else { return };
        let tmp = tempfile::tempdir().unwrap();
        let release = Release {
            version: "9.9.9".into(),
            notes: String::new(),
            published_at: None,
            url: None,
            assets: vec![
                GhAsset { name: name.clone(), browser_download_url: format!("https://example.com/{name}") },
                GhAsset { name: format!("{name}.sha256"), browser_download_url: format!("https://example.com/{name}.sha256") },
            ],
        };
        let exe = installed_server(tmp.path());
        let err = download_and_install(&http_agent(), &UpdaterConfig::default(), &release, &tmp.path().join("l"), &exe, None, &mut |_, _| {}).unwrap_err();
        assert!(err.contains("Váratlan letöltési cím"), "{err}");
        assert_eq!(fs::read(&exe).unwrap(), b"regi program");
    }
}
