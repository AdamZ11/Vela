//! Felhasználók, jelszavak és munkamenetek (bejelentkezett eszközök).
//!
//! - A jelszavak Argon2id-vel hash-elve kerülnek az adatbázisba.
//! - Bejelentkezéskor eszközönként egy munkamenet készül, véletlen tokennel. Az adatbázisban
//!   csak a token BLAKE3-hash-e van; az appok `Bearer` tokenként, a webes admin HttpOnly
//!   sütiként küldi vissza.
//! - A munkamenet tétlenség után lejár: web 30 nap, app 365 nap. Kiléptetni bármikor lehet.
//! - Amíg nincs felhasználó, a szerver egyszeri beállítókódot ír a naplóba és az adatmappába;
//!   ezzel lehet létrehozni az első admint.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow};
use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::ToSchema;

/// A felhasználó szerepe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Mindent kezel: zenetár, szkennelés, felhasználók.
    Admin,
    /// Böngészik, lejátszik, letölt.
    Listener,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Listener => "listener",
        }
    }

    /// Az adatbázisban tárolt alakból (a tábla csak ezt a kettőt engedi).
    pub fn from_db(s: &str) -> Self {
        if s == "admin" { Self::Admin } else { Self::Listener }
    }
}

/// A munkamenet fajtája.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum SessionKind {
    /// Az appok: a token a válaszban jön, `Authorization: Bearer` fejlécben küldik vissza.
    #[default]
    App,
    /// A webes admin: a token HttpOnly sütiben jön, a JavaScript nem fér hozzá.
    Web,
}

impl SessionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Web => "web",
        }
    }

    pub fn from_db(s: &str) -> Self {
        if s == "web" { Self::Web } else { Self::App }
    }

    /// Ennyi tétlenség után jár le.
    pub fn idle_limit(self) -> chrono::Duration {
        match self {
            Self::App => chrono::Duration::days(365),
            Self::Web => chrono::Duration::days(30),
        }
    }
}

pub const MIN_PASSWORD: usize = 8;
const MAX_PASSWORD: usize = 256;
const MAX_USERNAME: usize = 32;
const MAX_DISPLAY_NAME: usize = 64;

/// A felhasználónév ellenőrzése; a levágott alakot adja vissza.
pub fn check_username(name: &str) -> Result<String, &'static str> {
    let name = name.trim();
    let len = name.chars().count();
    if len == 0 || len > MAX_USERNAME {
        return Err("A felhasználónév 1–32 karakter legyen.");
    }
    if !name.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-')) {
        return Err("A felhasználónévben csak betű, szám, pont, aláhúzás és kötőjel lehet.");
    }
    Ok(name.to_owned())
}

/// A bejelentkezés kis- és nagybetű-független: ezen az alakon keres.
pub fn username_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// A jelszó ellenőrzése (hossz; nem lehet azonos a felhasználónévvel).
pub fn check_password(password: &str, username: &str) -> Result<(), &'static str> {
    let len = password.chars().count();
    if len < MIN_PASSWORD {
        return Err("A jelszó legalább 8 karakter legyen.");
    }
    if len > MAX_PASSWORD {
        return Err("A jelszó legfeljebb 256 karakter lehet.");
    }
    if username_key(password) == username_key(username) {
        return Err("A jelszó nem lehet azonos a felhasználónévvel.");
    }
    Ok(())
}

/// A megjelenített név: levágva, üresen `None`.
pub fn clean_display_name(name: Option<&str>) -> Result<Option<String>, &'static str> {
    let Some(name) = name.map(str::trim).filter(|n| !n.is_empty()) else { return Ok(None) };
    if name.chars().count() > MAX_DISPLAY_NAME {
        return Err("A megjelenített név legfeljebb 64 karakter lehet.");
    }
    Ok(Some(name.to_owned()))
}

/// Jelszó hash-elése (Argon2id, véletlen sóval). Lassú szándékosan, ezért külön szálon fut.
pub async fn hash_password(password: String) -> anyhow::Result<String> {
    tokio::task::spawn_blocking(move || {
        Argon2::default().hash_password(password.as_bytes()).map(|h| h.to_string()).map_err(|e| anyhow!("jelszó-hash: {e}"))
    })
    .await?
}

/// Jelszó ellenőrzése. Ha nincs hash (nincs ilyen felhasználó), egy álhash-sel ugyanannyi ideig
/// számol, hogy a válaszidőből ne derüljön ki, létezik-e a felhasználó.
pub async fn verify_password(password: String, hash: Option<String>) -> bool {
    tokio::task::spawn_blocking(move || {
        static DUMMY: OnceLock<String> = OnceLock::new();
        let exists = hash.is_some();
        let hash = hash.unwrap_or_else(|| {
            DUMMY.get_or_init(|| Argon2::default().hash_password(random_code().as_bytes()).map(|h| h.to_string()).unwrap_or_default()).clone()
        });
        let ok = PasswordHash::new(&hash).is_ok_and(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok());
        ok && exists
    })
    .await
    .unwrap_or(false)
}

/// Új munkamenet-token: `vela_` + 64 hexadecimális jegy (256 bit).
pub fn new_token() -> String {
    let mut bytes = [0u8; 32];
    rand::fill(&mut bytes);
    format!("vela_{}", bytes.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// A token tárolt alakja.
pub fn token_hash(token: &str) -> Vec<u8> {
    blake3::hash(token.trim().as_bytes()).as_bytes().to_vec()
}

/// Könnyen begépelhető véletlen kód, pl. `k7mq-x3pa-9rtn` (~59 bit): ideiglenes jelszónak és
/// beállítókódnak. A hasonló jelek (0/o, 1/l/i) kimaradnak.
pub fn random_code() -> String {
    const ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let limit = 256 - 256 % ALPHABET.len();
    let mut out = String::new();
    while out.len() < 14 {
        let mut b = [0u8; 1];
        rand::fill(&mut b);
        if usize::from(b[0]) >= limit {
            continue;
        }
        if out.len() == 4 || out.len() == 9 {
            out.push('-');
        }
        out.push(char::from(ALPHABET[usize::from(b[0]) % ALPHABET.len()]));
    }
    out
}

/// Időben állandó összehasonlítás (a kód ne legyen kitalálható a válaszidőből).
pub fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// A felhasználó a munkamenetével együtt (a hitelesítés eredménye).
#[derive(Debug, Clone)]
pub struct SessionUser {
    pub session_id: i64,
    pub kind: SessionKind,
    pub last_seen_at: DateTime<Utc>,
    pub user_id: i64,
    pub username: String,
    pub role: Role,
    pub must_change_password: bool,
}

/// A tokenhez tartozó élő munkamenet (nem lejárt, a felhasználó nincs letiltva).
pub async fn find_session(pool: &PgPool, token: &str) -> sqlx::Result<Option<SessionUser>> {
    let row = sqlx::query!(
        r#"SELECT s.id, s.kind, s.last_seen_at, u.id AS user_id, u.username, u.role, u.must_change_password
           FROM sessions s JOIN users u ON u.id = s.user_id
           WHERE s.token_hash = $1 AND NOT u.disabled
             AND s.last_seen_at > now() - CASE s.kind WHEN 'web' THEN interval '30 days' ELSE interval '365 days' END"#,
        token_hash(token)
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| SessionUser {
        session_id: r.id,
        kind: SessionKind::from_db(&r.kind),
        last_seen_at: r.last_seen_at,
        user_id: r.user_id,
        username: r.username,
        role: Role::from_db(&r.role),
        must_change_password: r.must_change_password,
    }))
}

/// A munkamenet utolsó használatának frissítése (a lejárat ettől számít).
pub async fn touch_session(pool: &PgPool, session_id: i64, ip: Option<String>) -> sqlx::Result<()> {
    sqlx::query!("UPDATE sessions SET last_seen_at = now(), last_ip = COALESCE($2, last_ip) WHERE id = $1", session_id, ip).execute(pool).await?;
    Ok(())
}

/// Új munkamenet; visszaadja az azonosítóját és a tokent (ez csak most látszik).
pub async fn create_session(
    pool: &PgPool,
    user_id: i64,
    kind: SessionKind,
    device_name: &str,
    client: Option<&str>,
    ip: Option<String>,
) -> sqlx::Result<(i64, String)> {
    let token = new_token();
    let id = sqlx::query_scalar!(
        "INSERT INTO sessions (user_id, token_hash, kind, device_name, client, last_ip) VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
        user_id,
        token_hash(&token),
        kind.as_str(),
        device_name,
        client,
        ip
    )
    .fetch_one(pool)
    .await?;
    sqlx::query!("UPDATE users SET last_login_at = now() WHERE id = $1", user_id).execute(pool).await?;
    // A lejárt munkamenetek takarítása.
    sqlx::query!(
        "DELETE FROM sessions WHERE last_seen_at < now() - CASE kind WHEN 'web' THEN interval '30 days' ELSE interval '365 days' END"
    )
    .execute(pool)
    .await?;
    Ok((id, token))
}

/// Ilyen felhasználónév már van.
#[derive(Debug, thiserror::Error)]
pub enum CreateUserError {
    #[error("ez a felhasználónév már foglalt")]
    Taken,
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

/// Új felhasználó (a név és a jelszó már ellenőrizve, a jelszó hash-elve).
pub async fn insert_user(
    db: impl sqlx::PgExecutor<'_>,
    username: &str,
    display_name: Option<&str>,
    role: Role,
    password_hash: &str,
    must_change_password: bool,
) -> Result<i64, CreateUserError> {
    let res = sqlx::query_scalar!(
        "INSERT INTO users (username, username_key, display_name, role, password_hash, must_change_password)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
        username,
        username_key(username),
        display_name,
        role.as_str(),
        password_hash,
        must_change_password
    )
    .fetch_one(db)
    .await;
    match res {
        Ok(id) => Ok(id),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Err(CreateUserError::Taken),
        Err(e) => Err(e.into()),
    }
}

/// Új felhasználó létrehozása ellenőrzéssel (a tesztek és a parancssor is ezt használja).
pub async fn create_user(pool: &PgPool, username: &str, password: &str, role: Role, must_change_password: bool) -> anyhow::Result<i64> {
    let username = check_username(username).map_err(|e| anyhow!(e))?;
    check_password(password, &username).map_err(|e| anyhow!(e))?;
    let hash = hash_password(password.to_owned()).await?;
    Ok(insert_user(pool, &username, None, role, &hash, must_change_password).await?)
}

/// Ideiglenes jelszó beállítása: az első belépéskor le kell cserélni, és minden eszköze kilép.
/// `None` jelszóval újat generál, és azt adja vissza.
pub async fn set_temporary_password(pool: &PgPool, user_id: i64, password: Option<String>) -> anyhow::Result<Option<String>> {
    let generated = password.is_none();
    let password = password.unwrap_or_else(random_code);
    let hash = hash_password(password.clone()).await?;
    let mut tx = pool.begin().await?;
    sqlx::query!("UPDATE users SET password_hash = $2, must_change_password = true, updated_at = now() WHERE id = $1", user_id, hash)
        .execute(&mut *tx)
        .await?;
    sqlx::query!("DELETE FROM sessions WHERE user_id = $1", user_id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(generated.then_some(password))
}

/// Parancssori jelszó-visszaállítás (`vela-server reset-password <név>`): új ideiglenes jelszó.
pub async fn reset_password(pool: &PgPool, username: &str) -> anyhow::Result<String> {
    let id = sqlx::query_scalar!("SELECT id FROM users WHERE username_key = $1", username_key(username))
        .fetch_optional(pool)
        .await?
        .with_context(|| format!("nincs „{}” nevű felhasználó", username.trim()))?;
    let password = set_temporary_password(pool, id, None).await?.context("ideiglenes jelszó")?;
    Ok(password)
}

pub async fn user_count(pool: &PgPool) -> sqlx::Result<i64> {
    sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM users"#).fetch_one(pool).await
}

/// Az első admin létrehozásához szükséges egyszeri kód.
#[derive(Debug)]
pub struct Setup {
    pub code: String,
    /// A kód fájlja az adatmappában (létrehozás után törlődik).
    pub file: Option<PathBuf>,
}

/// Induláskor: ha még nincs felhasználó, beállítókód (a meglévő fájlból, vagy új), és a
/// naplóba is kiírja. Ha már van felhasználó, a régi kódfájlt törli.
pub async fn prepare_setup(pool: &PgPool, data_dir: &Path) -> anyhow::Result<Option<Setup>> {
    let file = data_dir.join("setup-code");
    if user_count(pool).await? > 0 {
        if file.exists() {
            let _ = std::fs::remove_file(&file);
        }
        return Ok(None);
    }
    let code = match std::fs::read_to_string(&file) {
        Ok(c) if !c.trim().is_empty() => c.trim().to_owned(),
        _ => {
            let code = random_code();
            std::fs::create_dir_all(data_dir)?;
            std::fs::write(&file, format!("{code}\n")).with_context(|| format!("{} nem írható", file.display()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))?;
            }
            code
        }
    };
    tracing::warn!("Még nincs felhasználó. Az első admint ezzel a beállítókóddal hozhatod létre: {code} (a kód a {} fájlban is megvan)", file.display());
    Ok(Some(Setup { code, file: Some(file) }))
}

/// Sikertelen próbálkozások számlálója (bejelentkezés, beállítókód): kulcsonként legfeljebb
/// `max` hiba egy időablakban, utána az ablak végéig minden próbálkozás elutasítva.
pub struct Limiter {
    max: u32,
    window: Duration,
    failures: Mutex<HashMap<String, (u32, Instant)>>,
}

impl Limiter {
    pub fn new(max: u32, window: Duration) -> Self {
        Self { max, window, failures: Mutex::new(HashMap::new()) }
    }

    pub fn blocked(&self, key: &str) -> bool {
        let map = self.failures.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        map.get(key).is_some_and(|(n, since)| *n >= self.max && since.elapsed() < self.window)
    }

    pub fn failed(&self, key: &str) {
        let mut map = self.failures.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if map.len() > 10_000 {
            map.retain(|_, (_, since)| since.elapsed() < self.window);
        }
        let entry = map.entry(key.to_owned()).or_insert((0, Instant::now()));
        if entry.1.elapsed() >= self.window {
            *entry = (0, Instant::now());
        }
        entry.0 += 1;
    }

    pub fn reset(&self, key: &str) {
        self.failures.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(key);
    }
}

/// A hitelesítés állapota a szerverben.
pub struct Auth {
    /// Amíg nincs felhasználó: az első admin beállítókódja.
    pub setup: Mutex<Option<Setup>>,
    /// Hibás jelszavak és beállítókódok forrás (IP) és felhasználónév szerint: 10 hiba
    /// 15 percenként.
    pub per_account: Limiter,
    /// Hibás próbálkozások forrásonként (IP), bármely felhasználónévvel: 30 hiba 15 percenként.
    pub per_source: Limiter,
}

impl Auth {
    pub fn new(setup: Option<Setup>) -> Self {
        let window = Duration::from_secs(15 * 60);
        Self { setup: Mutex::new(setup), per_account: Limiter::new(10, window), per_source: Limiter::new(30, window) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usernames() {
        assert_eq!(check_username("  Ádám.Z_1-x "), Ok("Ádám.Z_1-x".into()));
        assert!(check_username("").is_err());
        assert!(check_username("van szóköz").is_err());
        assert!(check_username("a@b").is_err());
        assert!(check_username(&"x".repeat(33)).is_err());
        assert_eq!(username_key(" ÁdáM "), "ádám");
    }

    #[test]
    fn passwords() {
        assert!(check_password("rövid", "anna").is_err());
        assert!(check_password("Anna1234", "anna1234").is_err(), "nem lehet a felhasználónév");
        assert!(check_password("jó hosszú jelszó", "anna").is_ok());
        assert!(check_password("ékezetes", "anna").is_ok(), "8 karakter, nem 8 bájt");
        assert!(check_password(&"x".repeat(257), "anna").is_err());
    }

    #[test]
    fn display_names() {
        assert_eq!(clean_display_name(Some("  Anna  ")), Ok(Some("Anna".into())));
        assert_eq!(clean_display_name(Some("   ")), Ok(None));
        assert_eq!(clean_display_name(None), Ok(None));
        assert!(clean_display_name(Some(&"x".repeat(65))).is_err());
    }

    #[test]
    fn codes_and_tokens() {
        let c = random_code();
        assert_eq!(c.len(), 14);
        assert_eq!(c.matches('-').count(), 2);
        assert!(c.chars().all(|ch| ch == '-' || "abcdefghjkmnpqrstuvwxyz23456789".contains(ch)), "{c}");
        assert_ne!(random_code(), random_code());
        let t = new_token();
        assert!(t.starts_with("vela_") && t.len() == 69);
        assert_eq!(token_hash(&t), token_hash(&format!(" {t}\n")));
        assert_ne!(token_hash(&t), token_hash(&new_token()));
    }

    #[test]
    fn constant_time_compare() {
        assert!(same(b"abc", b"abc"));
        assert!(!same(b"abc", b"abd"));
        assert!(!same(b"abc", b"abcd"));
    }

    #[test]
    fn limiter_blocks_after_max_failures() {
        let l = Limiter::new(3, Duration::from_secs(60));
        for _ in 0..2 {
            l.failed("k");
        }
        assert!(!l.blocked("k"));
        l.failed("k");
        assert!(l.blocked("k"));
        assert!(!l.blocked("más"));
        l.reset("k");
        assert!(!l.blocked("k"));
        let short = Limiter::new(1, Duration::from_millis(1));
        short.failed("k");
        std::thread::sleep(Duration::from_millis(5));
        assert!(!short.blocked("k"), "az ablak lejárt");
    }

    #[tokio::test]
    async fn password_hash_roundtrip() {
        let h = hash_password("helyes jelszó".into()).await.unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(verify_password("helyes jelszó".into(), Some(h.clone())).await);
        assert!(!verify_password("rossz jelszó".into(), Some(h)).await);
        assert!(!verify_password("helyes jelszó".into(), None).await);
    }
}
