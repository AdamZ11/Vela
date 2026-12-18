//! Beállítások környezeti változókból (Dockerben a compose fájl adja őket).

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use chrono::NaiveTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// `VELA_DATABASE_URL` (vagy `DATABASE_URL`).
    pub database_url: String,
    /// `VELA_LISTEN`, alapból `0.0.0.0:8080`.
    pub listen: SocketAddr,
    /// `VELA_DATA_DIR`: borítók, az első admin beállítókódja. Alapból `./data`.
    pub data_dir: PathBuf,
    /// `VELA_LIBRARY`: a figyelt zenemappák, `;`-vel vagy sortöréssel elválasztva. Indításkor
    /// felveszi őket, ha még nincsenek meg (a többi az API-n kezelhető).
    pub library: Vec<PathBuf>,
    /// `VELA_VIDEOS`: a videoklipek és koncertfelvételek mappái (mint a `VELA_LIBRARY`).
    pub videos: Vec<PathBuf>,
    /// `VELA_SCAN_AT`: a napi szkennelés helyi ideje (`04:00`), vagy `ki`.
    pub scan_at: Option<NaiveTime>,
    /// `VELA_SCAN_ON_START`: induláskor szkenneljen-e (`igen`/`nem`), alapból igen.
    pub scan_on_start: bool,
    /// `VELA_SCAN_THREADS`: ennyi mappát olvas egyszerre; alapból a processzormagok fele.
    pub scan_threads: usize,
    /// `VELA_NAME`: a szerver neve (az admin felületen és az appokban), alapból `Vela`.
    pub name: String,
    /// `VELA_WEB_DIR`: a webes admin felület lefordított fájljai (`admin-web/dist`). Ha nincs
    /// megadva, a szerver csak az API-t szolgálja ki.
    pub web_dir: Option<PathBuf>,
    /// `VELA_FFMPEG`: az ffmpeg az átkódoláshoz; alapból a szerver mellettit (vagy az `ffmpeg`
    /// almappáét) használja, ha van, különben a `PATH`-ban keresi; `ki` esetén nincs átkódolás.
    pub ffmpeg: Option<PathBuf>,
    /// `VELA_FFPROBE`: az ffprobe (a videók adatai); alapból a `VELA_FFMPEG` mappájából, vagy
    /// mint az ffmpeget (a szerver mellől, majd a `PATH`-ból); `ki` esetén nincs.
    pub ffprobe: Option<PathBuf>,
    /// `VELA_MDNS`: hirdesse-e magát a helyi hálózaton (`igen`/`nem`), alapból igen.
    pub mdns: bool,
    /// `VELA_LRCLIB_URL`: az online dalszövegek forrása, alapból az lrclib.net. Csak akkor
    /// kérdezi, ha a webes adminban be van kapcsolva.
    pub lrclib_url: String,
    /// `VELA_MUSICBRAINZ_URL`: az online metaadatok forrása, alapból a musicbrainz.org. Csak
    /// akkor kérdezi, ha a webes adminban be van kapcsolva.
    pub musicbrainz_url: String,
    /// `VELA_COVERART_URL`: a borítók forrása, alapból a coverartarchive.org.
    pub coverart_url: String,
    /// `VELA_WIKIDATA_URL`: az előadók Wikipédia-cikkeinek kikereséséhez, alapból a
    /// www.wikidata.org. Csak akkor kérdezi, ha a webes adminban be van kapcsolva.
    pub wikidata_url: String,
    /// `VELA_WIKIPEDIA_URL`: az előadók leírásának és képének forrása `{lang}` helyőrzővel,
    /// alapból `https://{lang}.wikipedia.org`.
    pub wikipedia_url: String,
    /// `VELA_ANALYZER_TOKEN`: az elemző tokenje. Ha nincs megadva, a szerver az adatmappában
    /// lévő `analyzer-token` fájlt használja (és létrehozza).
    pub analyzer_token: Option<String>,
    /// `VELA_UPDATE`: keressen-e új szerververziót a GitHubon (`igen`/`ki`), alapból igen.
    pub update: bool,
    /// `VELA_UPDATE_REPO`: a kiadásokat adó GitHub-tároló, alapból `AdamZ11/Vela`.
    pub update_repo: String,
    /// `VELA_UPDATER_URL`: Dockerben a frissítő segédtároló címe (pl. `http://frissito:8090`).
    /// Nélküle a webes admin csak a kézi frissítés parancsát mutatja.
    pub updater_url: Option<String>,
    /// `VELA_UPDATER_TOKEN`: a frissítő segédtároló közös titka (a segédtároló ugyanezt kapja).
    pub updater_token: Option<String>,
}

pub const DEFAULT_LRCLIB_URL: &str = "https://lrclib.net";
pub const DEFAULT_MUSICBRAINZ_URL: &str = "https://musicbrainz.org";
pub const DEFAULT_COVERART_URL: &str = "https://coverartarchive.org";
pub const DEFAULT_WIKIDATA_URL: &str = "https://www.wikidata.org";
pub const DEFAULT_WIKIPEDIA_URL: &str = "https://{lang}.wikipedia.org";

fn yes_no(name: &str, value: Option<String>, default: bool) -> anyhow::Result<bool> {
    match value.map(|v| v.trim().to_lowercase()) {
        None => Ok(default),
        Some(v) if ["igen", "yes", "true", "1", "be", "on"].contains(&v.as_str()) => Ok(true),
        Some(v) if ["nem", "no", "false", "0", "ki", "off"].contains(&v.as_str()) => Ok(false),
        Some(v) => bail!("{name}: igen vagy nem, nem „{v}”"),
    }
}

/// Egy ffmpeg-eszköz a megadott ffmpeg mappájából (pl. `/opt/ffmpeg/bin/ffprobe`); ha az
/// ffmpegnek nincs mappája (vagy nincs ffmpeg), csak a neve (a `PATH`-ból).
fn sibling_tool(ffmpeg: Option<&Path>, name: &str) -> PathBuf {
    match ffmpeg.and_then(Path::parent).filter(|dir| !dir.as_os_str().is_empty()) {
        Some(dir) => {
            let ext = ffmpeg.and_then(Path::extension).map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
            dir.join(format!("{name}{ext}"))
        }
        None => PathBuf::from(name),
    }
}

/// A szerver mellett (vagy az `ffmpeg` almappában) lévő eszköz, ha van.
fn bundled_tool(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    [dir.join(&file), dir.join("ffmpeg").join(&file)].into_iter().find(|p| p.is_file())
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let get = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        let mut config = Self::from_vars(get)?;
        // Ha nincs megadva, a szerverrel együtt szállított ffmpeg/ffprobe az első (Windows-csomag).
        if get("VELA_FFMPEG").is_none() {
            config.ffmpeg = bundled_tool("ffmpeg").or(config.ffmpeg);
        }
        if get("VELA_FFMPEG").is_none() && get("VELA_FFPROBE").is_none() {
            config.ffprobe = bundled_tool("ffprobe").or(config.ffprobe);
        }
        Ok(config)
    }

    pub fn from_vars(get: impl Fn(&str) -> Option<String>) -> anyhow::Result<Self> {
        let database_url = get("VELA_DATABASE_URL")
            .or_else(|| get("DATABASE_URL"))
            .context("Hiányzik a VELA_DATABASE_URL (pl. postgres://vela:jelszo@db/vela)")?;
        let listen = get("VELA_LISTEN")
            .unwrap_or_else(|| "0.0.0.0:8080".into())
            .parse()
            .context("VELA_LISTEN: cím:port kell, pl. 0.0.0.0:8080")?;
        let paths = |v: Option<String>| -> Vec<PathBuf> {
            v.map(|v| v.split([';', '\n']).map(str::trim).filter(|p| !p.is_empty()).map(PathBuf::from).collect()).unwrap_or_default()
        };
        let library = paths(get("VELA_LIBRARY"));
        let videos = paths(get("VELA_VIDEOS"));
        let scan_at = match get("VELA_SCAN_AT").map(|v| v.trim().to_lowercase()) {
            None => Some(NaiveTime::from_hms_opt(4, 0, 0).expect("04:00")),
            Some(v) if ["ki", "off", "nem", "no"].contains(&v.as_str()) => None,
            Some(v) => Some(NaiveTime::parse_from_str(&v, "%H:%M").with_context(|| format!("VELA_SCAN_AT: óó:pp kell (pl. 04:00), nem „{v}”"))?),
        };
        let scan_on_start = yes_no("VELA_SCAN_ON_START", get("VELA_SCAN_ON_START"), true)?;
        let ffmpeg = match get("VELA_FFMPEG") {
            None => Some(PathBuf::from("ffmpeg")),
            Some(v) if ["ki", "off", "nem", "no"].contains(&v.trim().to_lowercase().as_str()) => None,
            Some(v) => Some(PathBuf::from(v.trim())),
        };
        let ffprobe = match get("VELA_FFPROBE") {
            None => Some(sibling_tool(ffmpeg.as_deref(), "ffprobe")),
            Some(v) if ["ki", "off", "nem", "no"].contains(&v.trim().to_lowercase().as_str()) => None,
            Some(v) => Some(PathBuf::from(v.trim())),
        };
        let default_threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).max(1));
        let scan_threads = match get("VELA_SCAN_THREADS") {
            None => default_threads,
            Some(v) => v.trim().parse().ok().filter(|n| *n > 0).with_context(|| format!("VELA_SCAN_THREADS: pozitív egész kell, nem „{v}”"))?,
        };
        let update_repo = get("VELA_UPDATE_REPO").map_or_else(|| crate::update::DEFAULT_REPO.to_owned(), |r| r.trim().to_owned());
        let valid_repo = update_repo.split_once('/').is_some_and(|(owner, repo)| {
            let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
            ok(owner) && ok(repo) && repo != ".."
        });
        if !valid_repo {
            bail!("VELA_UPDATE_REPO: tulajdonos/tároló kell (pl. AdamZ11/Vela), nem „{update_repo}”");
        }
        let updater_url = get("VELA_UPDATER_URL").map(|u| u.trim().trim_end_matches('/').to_owned());
        if let Some(u) = &updater_url
            && !(u.starts_with("http://") || u.starts_with("https://"))
        {
            bail!("VELA_UPDATER_URL: http:// vagy https:// cím kell (pl. http://frissito:8090), nem „{u}”");
        }
        let name = get("VELA_NAME").map_or_else(|| "Vela".to_owned(), |n| n.trim().chars().take(64).collect());
        Ok(Self {
            database_url,
            listen,
            data_dir: get("VELA_DATA_DIR").map_or_else(|| PathBuf::from("data"), PathBuf::from),
            library,
            videos,
            scan_at,
            scan_on_start,
            scan_threads,
            name,
            web_dir: get("VELA_WEB_DIR").map(PathBuf::from),
            ffmpeg,
            ffprobe,
            mdns: yes_no("VELA_MDNS", get("VELA_MDNS"), true)?,
            lrclib_url: get("VELA_LRCLIB_URL").map_or_else(|| DEFAULT_LRCLIB_URL.to_owned(), |u| u.trim().to_owned()),
            musicbrainz_url: get("VELA_MUSICBRAINZ_URL").map_or_else(|| DEFAULT_MUSICBRAINZ_URL.to_owned(), |u| u.trim().to_owned()),
            coverart_url: get("VELA_COVERART_URL").map_or_else(|| DEFAULT_COVERART_URL.to_owned(), |u| u.trim().to_owned()),
            wikidata_url: get("VELA_WIKIDATA_URL").map_or_else(|| DEFAULT_WIKIDATA_URL.to_owned(), |u| u.trim().to_owned()),
            wikipedia_url: get("VELA_WIKIPEDIA_URL").map_or_else(|| DEFAULT_WIKIPEDIA_URL.to_owned(), |u| u.trim().to_owned()),
            analyzer_token: get("VELA_ANALYZER_TOKEN"),
            update: yes_no("VELA_UPDATE", get("VELA_UPDATE"), true)?,
            update_repo,
            updater_url,
            updater_token: get("VELA_UPDATER_TOKEN").map(|t| t.trim().to_owned()),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn config(vars: &[(&str, &str)]) -> anyhow::Result<Config> {
        let map: HashMap<String, String> = vars.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        Config::from_vars(|k| map.get(k).cloned())
    }

    #[test]
    fn defaults() {
        let c = config(&[("DATABASE_URL", "postgres://x")]).unwrap();
        assert_eq!(c.listen.to_string(), "0.0.0.0:8080");
        assert_eq!(c.scan_at, NaiveTime::from_hms_opt(4, 0, 0));
        assert!(c.scan_on_start);
        assert!(c.library.is_empty());
        assert!(c.scan_threads >= 1);
        assert_eq!((c.name.as_str(), c.web_dir), ("Vela", None));
        assert_eq!((c.ffmpeg, c.mdns), (Some(PathBuf::from("ffmpeg")), true));
        assert_eq!(c.ffprobe, Some(PathBuf::from("ffprobe")));
        assert!(c.update);
        assert_eq!((c.update_repo.as_str(), c.updater_url, c.updater_token), ("AdamZ11/Vela", None, None));
    }

    #[test]
    fn parses_update_settings() {
        let c = config(&[
            ("DATABASE_URL", "x"),
            ("VELA_UPDATE", "ki"),
            ("VELA_UPDATE_REPO", "valaki/vela-fork"),
            ("VELA_UPDATER_URL", "http://frissito:8090/"),
            ("VELA_UPDATER_TOKEN", " titok "),
        ])
        .unwrap();
        assert!(!c.update);
        assert_eq!(c.update_repo, "valaki/vela-fork");
        assert_eq!((c.updater_url.as_deref(), c.updater_token.as_deref()), (Some("http://frissito:8090"), Some("titok")));
        assert!(config(&[("DATABASE_URL", "x"), ("VELA_UPDATE_REPO", "nincs-perjel")]).is_err());
        assert!(config(&[("DATABASE_URL", "x"), ("VELA_UPDATE_REPO", "a/b?c")]).is_err());
        assert!(config(&[("DATABASE_URL", "x"), ("VELA_UPDATER_URL", "frissito:8090")]).is_err());
    }

    #[test]
    fn parses_values() {
        let c = config(&[
            ("VELA_DATABASE_URL", "postgres://vela@db/vela"),
            ("VELA_LIBRARY", "/zene/Hi-Res; /zene/CD-rip\n/zene/DSD;"),
            ("VELA_VIDEOS", "/videok"),
            ("VELA_SCAN_AT", "ki"),
            ("VELA_SCAN_ON_START", "nem"),
            ("VELA_SCAN_THREADS", "3"),
            ("VELA_NAME", " vela-01 "),
            ("VELA_WEB_DIR", "/app/web"),
            ("VELA_FFMPEG", "ki"),
            ("VELA_MDNS", "nem"),
        ])
        .unwrap();
        assert_eq!((c.ffmpeg.as_deref(), c.ffprobe.as_deref(), c.mdns), (None, Some(Path::new("ffprobe")), false));
        let opt = config(&[("DATABASE_URL", "x"), ("VELA_FFMPEG", "/opt/ffmpeg/bin/ffmpeg")]).unwrap();
        assert_eq!((opt.ffmpeg, opt.ffprobe), (Some(PathBuf::from("/opt/ffmpeg/bin/ffmpeg")), Some(PathBuf::from("/opt/ffmpeg/bin/ffprobe"))));
        let exe = config(&[("DATABASE_URL", "x"), ("VELA_FFMPEG", "ffmpeg.exe"), ("VELA_FFPROBE", "ki")]).unwrap();
        assert_eq!((exe.ffmpeg, exe.ffprobe), (Some(PathBuf::from("ffmpeg.exe")), None));
        assert_eq!(sibling_tool(Some(Path::new("C:/Vela/ffmpeg/ffmpeg.exe")), "ffprobe"), PathBuf::from("C:/Vela/ffmpeg/ffprobe.exe"));
        assert_eq!(config(&[("DATABASE_URL", "x"), ("VELA_FFPROBE", "/usr/bin/ffprobe")]).unwrap().ffprobe, Some(PathBuf::from("/usr/bin/ffprobe")));
        assert_eq!((c.name.as_str(), c.web_dir.as_deref()), ("vela-01", Some(std::path::Path::new("/app/web"))));
        assert_eq!(c.library, [PathBuf::from("/zene/Hi-Res"), PathBuf::from("/zene/CD-rip"), PathBuf::from("/zene/DSD")]);
        assert_eq!(c.videos, [PathBuf::from("/videok")]);
        assert_eq!((c.scan_at, c.scan_on_start, c.scan_threads), (None, false, 3));
        assert_eq!(config(&[("DATABASE_URL", "x"), ("VELA_SCAN_AT", "23:30")]).unwrap().scan_at, NaiveTime::from_hms_opt(23, 30, 0));
    }

    #[test]
    fn rejects_bad_values() {
        assert!(config(&[]).is_err());
        assert!(config(&[("DATABASE_URL", "x"), ("VELA_SCAN_AT", "hajnal")]).is_err());
        assert!(config(&[("DATABASE_URL", "x"), ("VELA_SCAN_THREADS", "0")]).is_err());
        assert!(config(&[("DATABASE_URL", "x"), ("VELA_MDNS", "talán")]).is_err());
    }
}
