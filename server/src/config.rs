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
    /// `VELA_DATA_DIR`: borítók, admin-token. Alapból `./data`.
    pub data_dir: PathBuf,
    /// `VELA_LIBRARY`: a figyelt zenemappák, `;`-vel vagy sortöréssel elválasztva. Indításkor
    /// felveszi őket, ha még nincsenek meg (a többi az API-n kezelhető).
    pub library: Vec<PathBuf>,
    /// `VELA_ADMIN_TOKEN`. Ha nincs megadva, a szerver készít egyet az adatmappába.
    pub admin_token: Option<String>,
    /// `VELA_SCAN_AT`: a napi szkennelés helyi ideje (`04:00`), vagy `ki`.
    pub scan_at: Option<NaiveTime>,
    /// `VELA_SCAN_ON_START`: induláskor szkenneljen-e (`igen`/`nem`), alapból igen.
    pub scan_on_start: bool,
    /// `VELA_SCAN_THREADS`: ennyi mappát olvas egyszerre; alapból a processzormagok fele.
    pub scan_threads: usize,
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
        let scan_on_start = match get("VELA_SCAN_ON_START").map(|v| v.trim().to_lowercase()) {
            None => true,
            Some(v) if ["igen", "yes", "true", "1", "be", "on"].contains(&v.as_str()) => true,
            Some(v) if ["nem", "no", "false", "0", "ki", "off"].contains(&v.as_str()) => false,
            Some(v) => bail!("VELA_SCAN_ON_START: igen vagy nem, nem „{v}”"),
        };
        let default_threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).max(1));
        let scan_threads = match get("VELA_SCAN_THREADS") {
            None => default_threads,
            Some(v) => v.trim().parse().ok().filter(|n| *n > 0).with_context(|| format!("VELA_SCAN_THREADS: pozitív egész kell, nem „{v}”"))?,
        };
        Ok(Self {
            database_url,
            listen,
            data_dir: get("VELA_DATA_DIR").map_or_else(|| PathBuf::from("data"), PathBuf::from),
            library,
            admin_token: get("VELA_ADMIN_TOKEN").map(|t| t.trim().to_owned()),
            scan_at,
            scan_on_start,
            scan_threads,
        })
    }
}

/// Az admin-token: a beállított, vagy az adatmappában tárolt; ha egyik sincs, újat készít.
pub fn admin_token(config: &Config) -> anyhow::Result<String> {
    if let Some(t) = &config.admin_token {
        if t.len() < 16 {
            bail!("VELA_ADMIN_TOKEN: legalább 16 karakter legyen");
        }
        return Ok(t.clone());
    }
    let path = config.data_dir.join("admin-token");
    if let Ok(t) = std::fs::read_to_string(&path)
        && !t.trim().is_empty()
    {
        return Ok(t.trim().to_owned());
    }
    let mut bytes = [0u8; 24];
    rand::fill(&mut bytes);
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    std::fs::create_dir_all(&config.data_dir)?;
    std::fs::write(&path, format!("{token}\n")).with_context(|| format!("{} nem írható", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    }
    tracing::info!("új admin-token készült: {}", path.display());
    Ok(token)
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
    }

    #[test]
    fn parses_values() {
        let c = config(&[
            ("VELA_DATABASE_URL", "postgres://vela@db/vela"),
            ("VELA_LIBRARY", "/zene/Hi-Res; /zene/CD-rip\n/zene/DSD;"),
            ("VELA_SCAN_AT", "ki"),
            ("VELA_SCAN_ON_START", "nem"),
            ("VELA_SCAN_THREADS", "3"),
        ])
        .unwrap();
        assert_eq!(c.library, [PathBuf::from("/zene/Hi-Res"), PathBuf::from("/zene/CD-rip"), PathBuf::from("/zene/DSD")]);
        assert_eq!((c.scan_at, c.scan_on_start, c.scan_threads), (None, false, 3));
        assert_eq!(config(&[("DATABASE_URL", "x"), ("VELA_SCAN_AT", "23:30")]).unwrap().scan_at, NaiveTime::from_hms_opt(23, 30, 0));
    }

    #[test]
    fn rejects_bad_values() {
        assert!(config(&[]).is_err());
        assert!(config(&[("DATABASE_URL", "x"), ("VELA_SCAN_AT", "hajnal")]).is_err());
        assert!(config(&[("DATABASE_URL", "x"), ("VELA_SCAN_THREADS", "0")]).is_err());
    }

    #[test]
    fn token_is_created_once() {
        let dir = tempfile::tempdir().unwrap();
        let c = Config { data_dir: dir.path().to_path_buf(), ..config(&[("DATABASE_URL", "x")]).unwrap() };
        let t = admin_token(&c).unwrap();
        assert_eq!(t.len(), 48);
        assert_eq!(admin_token(&c).unwrap(), t);
        let short = Config { admin_token: Some("rovid".into()), ..c };
        assert!(admin_token(&short).is_err());
    }
}
