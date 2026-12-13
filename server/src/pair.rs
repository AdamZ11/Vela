//! Párosítás: belépés jelszó nélkül egy már bejelentkezett eszköz segítségével.
//!
//! Két irány van, mindkettő egyszer használható, 6 jegyű kóddal (a QR-kód is ezt viszi):
//! - **Kód adása** ([`Pairing::grant`]): a bejelentkezett eszköz (Windows app, webes admin)
//!   kódot kér és megmutatja; az új eszköz (telefon) beolvassa, és ugyanazzal a fiókkal belép.
//! - **Kód kérése** ([`Pairing::request`]): az új eszköz (a belépőképernyőn álló Windows app)
//!   kér kódot és megmutatja; a bejelentkezett telefon beolvassa, megnézi az eszköz nevét, és
//!   jóváhagyja. Az új eszköz közben egy titokkal kérdezgeti az állapotot, és jóváhagyás után
//!   megkapja a munkamenetét. A titok nélkül a kód önmagában nem ér semmit.
//!
//! A kódok a szerver memóriájában vannak (újraindításkor elvesznek), 2 percig érvényesek.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};

use crate::auth;

/// Ennyi ideig érvényes egy kód.
pub const CODE_TTL: Duration = Duration::from_secs(120);
/// Jóváhagyás után ennyi ideje van az új eszköznek átvenni a munkamenetét.
pub const CLAIM_TTL: Duration = Duration::from_secs(60);
/// Egyszerre legfeljebb ennyi élő kód lehet (a kéréseket bárki indíthatja).
const MAX_LIVE: usize = 500;
/// Egy forrásból (IP) egyszerre legfeljebb ennyi élő kódkérés.
const MAX_REQUESTS_PER_SOURCE: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrantState {
    Pending,
    /// Ezzel az eszköznévvel beléptek vele.
    Used(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestState {
    Pending,
    /// Ez a felhasználó hagyta jóvá.
    Approved(i64),
    Rejected,
}

#[derive(Debug, Clone)]
enum Kind {
    Grant { user_id: i64, state: GrantState },
    Request { secret_hash: Vec<u8>, device_name: String, client: Option<String>, source: String, state: RequestState },
}

#[derive(Debug, Clone)]
struct Entry {
    kind: Kind,
    expires: Instant,
}

/// Egy kiadott kód.
#[derive(Debug, Clone)]
pub struct Code {
    /// 6 számjegy, pl. `482913`.
    pub code: String,
    pub expires_at: DateTime<Utc>,
}

/// Egy kódkérés adatai a jóváhagyó eszköznek.
#[derive(Debug, Clone)]
pub struct RequestInfo {
    pub device_name: String,
    pub client: Option<String>,
    pub expires_at: DateTime<Utc>,
}

/// A kódkérő eszköz kérdésére adott válasz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Claim {
    Pending(DateTime<Utc>),
    /// Jóváhagyták: ezzel a felhasználóval és eszköznévvel kell munkamenetet nyitni (a kód
    /// ezzel elhasználódott).
    Approved { user_id: i64, device_name: String, client: Option<String> },
    Rejected,
    /// Nincs ilyen kód, lejárt, vagy rossz a titok.
    Invalid,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PairError {
    #[error("A kód hibás vagy lejárt.")]
    Invalid,
    #[error("Túl sok párosítási kérés; próbáld újra pár perc múlva.")]
    Busy,
}

#[derive(Default)]
pub struct Pairing {
    entries: Mutex<HashMap<String, Entry>>,
}

fn wall(at: Instant) -> DateTime<Utc> {
    let left = at.saturating_duration_since(Instant::now());
    Utc::now() + chrono::Duration::from_std(left).unwrap_or_default()
}

/// A begépelt kód egységes alakja: csak a számjegyek („482 913” → „482913”).
pub fn normalize(code: &str) -> String {
    code.chars().filter(char::is_ascii_digit).collect()
}

impl Pairing {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Entry>> {
        let mut map = self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let now = Instant::now();
        map.retain(|_, e| e.expires > now);
        map
    }

    fn insert(map: &mut HashMap<String, Entry>, kind: Kind) -> Result<Code, PairError> {
        if map.len() >= MAX_LIVE {
            return Err(PairError::Busy);
        }
        let code = loop {
            let mut b = [0u8; 4];
            rand::fill(&mut b);
            let c = format!("{:06}", u32::from_le_bytes(b) % 1_000_000);
            if !map.contains_key(&c) {
                break c;
            }
        };
        let expires = Instant::now() + CODE_TTL;
        map.insert(code.clone(), Entry { kind, expires });
        Ok(Code { code, expires_at: wall(expires) })
    }

    /// Kód adása: aki beváltja, ennek a felhasználónak a nevében lép be.
    pub fn grant(&self, user_id: i64) -> Result<Code, PairError> {
        Self::insert(&mut self.lock(), Kind::Grant { user_id, state: GrantState::Pending })
    }

    /// A kiadott kód állapota (csak a kiadó felhasználónak); `None`, ha nincs ilyen, vagy lejárt.
    pub fn grant_state(&self, code: &str, user_id: i64) -> Option<(GrantState, DateTime<Utc>)> {
        let map = self.lock();
        match map.get(&normalize(code)) {
            Some(Entry { kind: Kind::Grant { user_id: owner, state }, expires }) if *owner == user_id => Some((state.clone(), wall(*expires))),
            _ => None,
        }
    }

    /// Kód beváltása: a felhasználó azonosítója, akinek a nevében az új eszköz beléphet.
    pub fn redeem(&self, code: &str, device_name: &str) -> Result<i64, PairError> {
        let mut map = self.lock();
        match map.get_mut(&normalize(code)) {
            Some(Entry { kind: Kind::Grant { user_id, state }, .. }) if *state == GrantState::Pending => {
                *state = GrantState::Used(device_name.to_owned());
                Ok(*user_id)
            }
            _ => Err(PairError::Invalid),
        }
    }

    /// Kód kérése egy még be nem jelentkezett eszköznek. Visszaadja a kódot és a titkot, amivel
    /// az eszköz az állapotot kérdezheti.
    pub fn request(&self, device_name: &str, client: Option<String>, source: &str) -> Result<(Code, String), PairError> {
        let mut map = self.lock();
        let from_source = map.values().filter(|e| matches!(&e.kind, Kind::Request { source: s, .. } if s == source)).count();
        if from_source >= MAX_REQUESTS_PER_SOURCE {
            return Err(PairError::Busy);
        }
        let secret = auth::new_token();
        let kind = Kind::Request {
            secret_hash: auth::token_hash(&secret),
            device_name: device_name.to_owned(),
            client,
            source: source.to_owned(),
            state: RequestState::Pending,
        };
        Ok((Self::insert(&mut map, kind)?, secret))
    }

    /// A kódkérés adatai a jóváhagyáshoz.
    pub fn request_info(&self, code: &str) -> Option<RequestInfo> {
        let map = self.lock();
        match map.get(&normalize(code)) {
            Some(Entry { kind: Kind::Request { device_name, client, state: RequestState::Pending, .. }, expires }) => {
                Some(RequestInfo { device_name: device_name.clone(), client: client.clone(), expires_at: wall(*expires) })
            }
            _ => None,
        }
    }

    /// Jóváhagyás (`approve`) vagy elutasítás. Csak függő kérésnél lehet.
    pub fn decide(&self, code: &str, user_id: i64, approve: bool) -> Result<(), PairError> {
        let mut map = self.lock();
        match map.get_mut(&normalize(code)) {
            Some(Entry { kind: Kind::Request { state, .. }, expires }) if *state == RequestState::Pending => {
                if approve {
                    *state = RequestState::Approved(user_id);
                    *expires = Instant::now() + CLAIM_TTL;
                } else {
                    *state = RequestState::Rejected;
                }
                Ok(())
            }
            _ => Err(PairError::Invalid),
        }
    }

    /// A kódkérő eszköz kérdése; jóváhagyás után egyszer adja vissza az eredményt.
    pub fn claim(&self, code: &str, secret: &str) -> Claim {
        let mut map = self.lock();
        let code = normalize(code);
        let Some(Entry { kind: Kind::Request { secret_hash, state, .. }, expires }) = map.get(&code) else {
            return Claim::Invalid;
        };
        if !auth::same(secret_hash, &auth::token_hash(secret)) {
            return Claim::Invalid;
        }
        match state.clone() {
            RequestState::Pending => Claim::Pending(wall(*expires)),
            RequestState::Rejected => {
                map.remove(&code);
                Claim::Rejected
            }
            RequestState::Approved(user_id) => {
                let Some(Entry { kind: Kind::Request { device_name, client, .. }, .. }) = map.remove(&code) else { return Claim::Invalid };
                Claim::Approved { user_id, device_name, client }
            }
        }
    }

    #[cfg(test)]
    fn expire_all(&self) {
        let mut map = self.entries.lock().unwrap();
        for e in map.values_mut() {
            e.expires = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_six_digits_and_normalized() {
        let p = Pairing::new();
        let c = p.grant(1).unwrap();
        assert_eq!(c.code.len(), 6);
        assert!(c.code.chars().all(|ch| ch.is_ascii_digit()));
        assert_eq!(normalize(" 482 913\n"), "482913");
        assert_eq!(normalize("482-913"), "482913");
        let spaced = format!("{} {}", &c.code[..3], &c.code[3..]);
        assert_eq!(p.grant_state(&spaced, 1).map(|s| s.0), Some(GrantState::Pending));
    }

    #[test]
    fn grant_is_single_use_and_private() {
        let p = Pairing::new();
        let c = p.grant(7).unwrap().code;
        assert_eq!(p.grant_state(&c, 8), None, "más felhasználó nem látja");
        assert_eq!(p.redeem(&c, "Pixel 8"), Ok(7));
        assert_eq!(p.redeem(&c, "Másik"), Err(PairError::Invalid), "egyszer használható");
        assert_eq!(p.grant_state(&c, 7).map(|s| s.0), Some(GrantState::Used("Pixel 8".into())));
        assert_eq!(p.redeem("000000x", "x"), Err(PairError::Invalid));
    }

    #[test]
    fn request_flow() {
        let p = Pairing::new();
        let (c, secret) = p.request("Nappali PC", Some("Vela Windows".into()), "1.2.3.4").unwrap();
        let info = p.request_info(&c.code).unwrap();
        assert_eq!(info.device_name, "Nappali PC");
        assert!(matches!(p.claim(&c.code, &secret), Claim::Pending(_)));
        assert_eq!(p.claim(&c.code, "rossz titok"), Claim::Invalid);
        assert!(p.grant_state(&c.code, 1).is_none(), "kérés, nem adott kód");
        assert_eq!(p.redeem(&c.code, "x"), Err(PairError::Invalid), "a kérés kódja nem váltható be");
        p.decide(&c.code, 5, true).unwrap();
        assert_eq!(p.decide(&c.code, 6, true), Err(PairError::Invalid), "már eldőlt");
        assert!(p.request_info(&c.code).is_none());
        assert_eq!(p.claim(&c.code, &secret), Claim::Approved { user_id: 5, device_name: "Nappali PC".into(), client: Some("Vela Windows".into()) });
        assert_eq!(p.claim(&c.code, &secret), Claim::Invalid, "egyszer adja ki");
    }

    #[test]
    fn rejected_and_expired() {
        let p = Pairing::new();
        let (c, secret) = p.request("PC", None, "src").unwrap();
        p.decide(&c.code, 1, false).unwrap();
        assert_eq!(p.claim(&c.code, &secret), Claim::Rejected);
        assert_eq!(p.claim(&c.code, &secret), Claim::Invalid);

        let g = p.grant(1).unwrap().code;
        let (r, secret) = p.request("PC", None, "src").unwrap();
        p.expire_all();
        assert_eq!(p.redeem(&g, "x"), Err(PairError::Invalid));
        assert_eq!(p.claim(&r.code, &secret), Claim::Invalid);
    }

    #[test]
    fn requests_are_limited_per_source() {
        let p = Pairing::new();
        for _ in 0..MAX_REQUESTS_PER_SOURCE {
            p.request("PC", None, "egy").unwrap();
        }
        assert_eq!(p.request("PC", None, "egy").map(|_| ()), Err(PairError::Busy));
        assert!(p.request("PC", None, "másik").is_ok());
    }
}
