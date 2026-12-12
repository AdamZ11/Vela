//! Beállítások környezeti változókból (Dockerben a compose fájl adja őket).

use std::net::SocketAddr;
use std::path::PathBuf;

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
    /// `VELA_FFMPEG`: az ffmpeg az átkódoláshoz; alapból a `PATH`-ban keresi, `ki` esetén
    /// nincs átkódolás.
    pub ffmpeg: Option<PathBuf>,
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
    /// `VELA_ANALYZER_TOKEN`: az elemző tokenje. Ha nincs megadva, a szerver az adatmappában
    /// lévő `analyzer-token` fájlt használja (és létrehozza).
    pub analyzer_token: Option<String>,
}

pub const DEFAULT_LRCLIB_URL: &str = "https://lrclib.net";
pub const DEFAULT_MUSICBRAINZ_URL: &str = "https://musicbrainz.org";
pub const DEFAULT_COVERART_URL: &str = "https://coverartarchive.org";

fn yes_no(name: &str, value: Option<String>, default: bool) -> anyhow::Result<bool> {
    match value.map(|v| v.trim().to_lowercase()) {
        None => Ok(default),
        Some(v) if ["igen", "yes", "true", "1", "be", "on"].contains(&v.as_str()) => Ok(true),
        Some(v) if ["nem", "no", "false", "0", "ki", "off"].contains(&v.as_str()) => Ok(false),
        Some(v) => bail!("{name}: igen vagy nem, nem „{v}”"),
    }
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        Self::from_vars(|name| std::env::var(name).ok().filter(|v| !v.trim().is_empty()))
    }

    pub fn from_vars(get: impl Fn(&str) -> Option<String>) -> anyhow::Result<Self> {
        let database_url = get("VELA_DATABASE_URL")
            .or_else(|| get("DATABASE_URL"))
            .context("Hiányzik a VELA_DATABASE_URL (pl. postgres://vela:jelszo@db/vela)")?;
        let listen = get("VELA_LISTEN")
            .unwrap_or_else(|| "0.0.0.0:8080".into())
            .parse()
            .context("VELA_LISTEN: cím:port kell, pl. 0.0.0.0:8080")?;
        let library = get("VELA_LIBRARY")
            .map(|v| v.split([';', '\n']).map(str::trim).filter(|p| !p.is_empty()).map(PathBuf::from).collect())
            .unwrap_or_default();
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
        let default_threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).max(1));
        let scan_threads = match get("VELA_SCAN_THREADS") {
            None => default_threads,
            Some(v) => v.trim().parse().ok().filter(|n| *n > 0).with_context(|| format!("VELA_SCAN_THREADS: pozitív egész kell, nem „{v}”"))?,
        };
        let name = get("VELA_NAME").map_or_else(|| "Vela".to_owned(), |n| n.trim().chars().take(64).collect());
        Ok(Self {
            database_url,
            listen,
            data_dir: get("VELA_DATA_DIR").map_or_else(|| PathBuf::from("data"), PathBuf::from),
            library,
            scan_at,
            scan_on_start,
            scan_threads,
            name,
            web_dir: get("VELA_WEB_DIR").map(PathBuf::from),
            ffmpeg,
            mdns: yes_no("VELA_MDNS", get("VELA_MDNS"), true)?,
            lrclib_url: get("VELA_LRCLIB_URL").map_or_else(|| DEFAULT_LRCLIB_URL.to_owned(), |u| u.trim().to_owned()),
            musicbrainz_url: get("VELA_MUSICBRAINZ_URL").map_or_else(|| DEFAULT_MUSICBRAINZ_URL.to_owned(), |u| u.trim().to_owned()),
            coverart_url: get("VELA_COVERART_URL").map_or_else(|| DEFAULT_COVERART_URL.to_owned(), |u| u.trim().to_owned()),
            analyzer_token: get("VELA_ANALYZER_TOKEN"),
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
    }

    #[test]
    fn parses_values() {
        let c = config(&[
            ("VELA_DATABASE_URL", "postgres://vela@db/vela"),
            ("VELA_LIBRARY", "/zene/Hi-Res; /zene/CD-rip\n/zene/DSD;"),
            ("VELA_SCAN_AT", "ki"),
            ("VELA_SCAN_ON_START", "nem"),
            ("VELA_SCAN_THREADS", "3"),
            ("VELA_NAME", " vela-01 "),
            ("VELA_WEB_DIR", "/app/web"),
            ("VELA_FFMPEG", "ki"),
            ("VELA_MDNS", "nem"),
        ])
        .unwrap();
        assert_eq!((c.ffmpeg.as_deref(), c.mdns), (None, false));
        assert_eq!(config(&[("DATABASE_URL", "x"), ("VELA_FFMPEG", "/opt/ffmpeg/bin/ffmpeg")]).unwrap().ffmpeg, Some(PathBuf::from("/opt/ffmpeg/bin/ffmpeg")));
        assert_eq!((c.name.as_str(), c.web_dir.as_deref()), ("vela-01", Some(std::path::Path::new("/app/web"))));
        assert_eq!(c.library, [PathBuf::from("/zene/Hi-Res"), PathBuf::from("/zene/CD-rip"), PathBuf::from("/zene/DSD")]);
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
