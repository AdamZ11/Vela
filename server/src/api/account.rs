//! Bejelentkezés, kilépés, a saját fiók és eszközök; a hitelesítés middleware-jei.
//!
//! A munkamenet tokenje kétféleképpen érkezhet: `Authorization: Bearer <token>` (appok), vagy
//! a `vela_session` HttpOnly sütiben (webes admin). Sütis kérésnél a módosító kéréseknek
//! ugyanarról az oldalról kell jönniük (`Origin`), és a süti `SameSite=Strict`.

use std::convert::Infallible;
use std::net::SocketAddr;

use axum::Json;
use axum::extract::{ConnectInfo, Extension, FromRequestParts, Path, Request, State};
use axum::http::header::{AUTHORIZATION, COOKIE, HOST, ORIGIN, SET_COOKIE, USER_AGENT};
use axum::http::request::Parts;
use axum::http::{Extensions, HeaderMap, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::ToSchema;

use super::AppState;
use super::error::{ApiError, ApiResult, ErrorBody};
use crate::auth::{self, Role, SessionKind};

/// A süti neve.
pub const COOKIE_NAME: &str = "vela_session";

/// A bejelentkezett felhasználó (a hitelesítő middleware teszi a kérésbe).
#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub id: i64,
    pub username: String,
    pub role: Role,
    pub session_id: i64,
    /// A munkamenet fajtája (az app eszközként csatlakozhat a Connecthez).
    pub session_kind: SessionKind,
    pub must_change_password: bool,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: i64,
    pub username: String,
    pub display_name: Option<String>,
    pub role: Role,
    /// Ideiglenes jelszóval lépett be: amíg nem cseréli le, csak a saját fiókját érheti el.
    pub must_change_password: bool,
    pub disabled: bool,
    pub created_at: DateTime<Utc>,
    pub last_login_at: Option<DateTime<Utc>>,
}

/// Egy bejelentkezett eszköz.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: i64,
    pub user_id: i64,
    pub username: String,
    pub kind: SessionKind,
    pub device_name: String,
    /// A kliens leírása (User-Agent).
    pub client: Option<String>,
    pub created_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    pub last_ip: Option<String>,
    /// Ez a kérést küldő munkamenet.
    pub current: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    /// Az eszköz neve a listában (pl. „Nappali PC”).
    pub device_name: Option<String>,
    /// `app` (alapból): a token a válaszban jön; `web`: HttpOnly sütiben.
    #[serde(default)]
    pub kind: SessionKind,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LoginResult {
    pub user: User,
    pub session: Session,
    /// A munkamenet tokenje (csak `app` fajtánál; csak most látszik, az eszköz tárolja).
    pub token: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SetupStatus {
    /// Még nincs felhasználó: az első admin a beállítókóddal hozható létre.
    pub needed: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetupRequest {
    /// A beállítókód a szerver naplójából vagy az adatmappa `setup-code` fájljából.
    pub code: String,
    pub username: String,
    pub password: String,
    pub display_name: Option<String>,
    pub device_name: Option<String>,
    #[serde(default)]
    pub kind: SessionKind,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Me {
    pub user: User,
    pub session: Session,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MeUpdate {
    /// Üres szöveggel törlődik.
    pub display_name: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PasswordChange {
    pub current_password: String,
    pub new_password: String,
}

/// A kérés forrása: IP-cím, kliens, HTTPS-e (fordított proxy mögött az `X-Forwarded-Proto`).
pub struct ClientInfo {
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub secure: bool,
}

impl ClientInfo {
    fn from_parts(headers: &HeaderMap, extensions: &Extensions) -> Self {
        let text = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).map(str::trim).filter(|v| !v.is_empty());
        Self {
            ip: extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip().to_string()),
            user_agent: text(USER_AGENT.as_str()).map(|v| v.chars().take(200).collect()),
            secure: text("x-forwarded-proto").is_some_and(|p| p.eq_ignore_ascii_case("https")),
        }
    }

    /// A próbálkozások korlátozásának kulcsa.
    pub fn source(&self) -> String {
        self.ip.clone().unwrap_or_else(|| "?".into())
    }
}

impl<S: Send + Sync> FromRequestParts<S> for ClientInfo {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Infallible> {
        Ok(Self::from_parts(&parts.headers, &parts.extensions))
    }
}

fn session_cookie(token: &str, secure: bool) -> HeaderValue {
    let max_age = SessionKind::Web.idle_limit().num_seconds();
    let secure = if secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!("{COOKIE_NAME}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={max_age}{secure}")).expect("süti")
}

fn clear_cookie(secure: bool) -> HeaderValue {
    let secure = if secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!("{COOKIE_NAME}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0{secure}")).expect("süti")
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(AUTHORIZATION)?.to_str().ok()?.trim();
    let (scheme, token) = value.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim().to_owned()).filter(|t| !t.is_empty())
}

fn cookie_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|part| part.trim().strip_prefix(COOKIE_NAME)?.strip_prefix('=').map(str::to_owned))
        .filter(|t| !t.is_empty())
}

/// Más oldalról jött-e a kérés (az `Origin` gépneve eltér a `Host`-tól).
fn cross_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(ORIGIN).and_then(|v| v.to_str().ok()) else { return false };
    let Some((_, origin_host)) = origin.split_once("://") else { return true };
    let origin_host = origin_host.trim_end_matches('/');
    let hosts = [headers.get(HOST), headers.get("x-forwarded-host")];
    !hosts.into_iter().flatten().filter_map(|h| h.to_str().ok()).any(|h| h.trim().eq_ignore_ascii_case(origin_host))
}

/// Hitelesítés: a tokenhez tartozó élő munkamenet kell. A munkamenet utolsó használatát
/// legfeljebb ötpercenként frissíti (sütinél a süti lejáratát is).
pub async fn authenticate(State(s): State<AppState>, mut req: Request, next: Next) -> Result<Response, ApiError> {
    let headers = req.headers();
    let (token, via_cookie) = match bearer(headers) {
        Some(t) => (t, false),
        None => (cookie_token(headers).ok_or_else(ApiError::unauthorized)?, true),
    };
    if via_cookie && !req.method().is_safe() && cross_origin(headers) {
        return Err(ApiError::forbidden("cross_origin", "Más oldalról érkezett kérés; nyisd meg a Vela felületét közvetlenül."));
    }
    let info = ClientInfo::from_parts(req.headers(), req.extensions());
    let found = auth::find_session(&s.pool, &token).await?.ok_or_else(ApiError::unauthorized)?;
    let stale = Utc::now() - found.last_seen_at > chrono::Duration::minutes(5);
    if stale {
        auth::touch_session(&s.pool, found.session_id, info.ip.clone()).await?;
    }
    req.extensions_mut().insert(CurrentUser {
        id: found.user_id,
        username: found.username,
        role: found.role,
        session_id: found.session_id,
        session_kind: found.kind,
        must_change_password: found.must_change_password,
    });
    let mut res = next.run(req).await;
    let sets_cookie = res.headers().get_all(SET_COOKIE).iter().any(|v| v.as_bytes().starts_with(COOKIE_NAME.as_bytes()));
    if stale && via_cookie && found.kind == SessionKind::Web && !sets_cookie {
        res.headers_mut().append(SET_COOKIE, session_cookie(&token, info.secure));
    }
    Ok(res)
}

fn password_change_required() -> ApiError {
    ApiError::forbidden("password_change_required", "Ideiglenes jelszóval léptél be: előbb változtasd meg (/api/me/password).")
}

/// A zenetár és a lejátszás: bármely felhasználó, ha már lecserélte az ideiglenes jelszavát.
pub async fn require_user(Extension(me): Extension<CurrentUser>, req: Request, next: Next) -> Result<Response, ApiError> {
    if me.must_change_password {
        return Err(password_change_required());
    }
    Ok(next.run(req).await)
}

/// Az admin végpontok.
pub async fn require_admin(Extension(me): Extension<CurrentUser>, req: Request, next: Next) -> Result<Response, ApiError> {
    if me.must_change_password {
        return Err(password_change_required());
    }
    if me.role != Role::Admin {
        return Err(ApiError::forbidden("forbidden", "Ehhez admin jogosultság kell."));
    }
    Ok(next.run(req).await)
}

pub async fn load_users(pool: &PgPool, id: Option<i64>) -> sqlx::Result<Vec<User>> {
    let rows = sqlx::query!(
        "SELECT id, username, display_name, role, must_change_password, disabled, created_at, last_login_at
         FROM users WHERE $1::bigint IS NULL OR id = $1 ORDER BY username_key",
        id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| User {
            id: r.id,
            username: r.username,
            display_name: r.display_name,
            role: Role::from_db(&r.role),
            must_change_password: r.must_change_password,
            disabled: r.disabled,
            created_at: r.created_at,
            last_login_at: r.last_login_at,
        })
        .collect())
}

pub async fn load_user(pool: &PgPool, id: i64) -> ApiResult<User> {
    load_users(pool, Some(id)).await?.pop().ok_or_else(|| ApiError::not_found("felhasználó"))
}

/// Élő munkamenetek: egy felhasználóé vagy mindenkié, illetve egy adott.
pub async fn load_sessions(pool: &PgPool, user_id: Option<i64>, id: Option<i64>, current: i64) -> sqlx::Result<Vec<Session>> {
    let rows = sqlx::query!(
        "SELECT s.id, s.user_id, u.username, s.kind, s.device_name, s.client, s.created_at, s.last_seen_at, s.last_ip
         FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE ($1::bigint IS NULL OR s.user_id = $1) AND ($2::bigint IS NULL OR s.id = $2)
           AND s.last_seen_at > now() - CASE s.kind WHEN 'web' THEN interval '30 days' ELSE interval '365 days' END
         ORDER BY s.last_seen_at DESC",
        user_id,
        id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| Session {
            current: r.id == current,
            id: r.id,
            user_id: r.user_id,
            username: r.username,
            kind: SessionKind::from_db(&r.kind),
            device_name: r.device_name,
            client: r.client,
            created_at: r.created_at,
            last_seen_at: r.last_seen_at,
            last_ip: r.last_ip,
        })
        .collect())
}

/// Az eszköz neve a listákban: levágva, legfeljebb 64 karakter, üresen alapnév.
pub fn device_label(device_name: Option<&str>, kind: SessionKind) -> String {
    device_name
        .map(|d| d.trim().chars().take(64).collect::<String>())
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| if kind == SessionKind::Web { "Böngésző".into() } else { "Ismeretlen eszköz".into() })
}

/// Új munkamenet, és a belépés válasza (`web` fajtánál a token sütiben). A kliens leírása
/// (`client`) alapból a kérés User-Agent fejléce.
pub async fn start_session(
    s: &AppState,
    user_id: i64,
    kind: SessionKind,
    device_name: Option<String>,
    client: Option<&str>,
    info: &ClientInfo,
) -> ApiResult<Response> {
    let device = device_label(device_name.as_deref(), kind);
    let client = client.or(info.user_agent.as_deref());
    let (session_id, token) = auth::create_session(&s.pool, user_id, kind, &device, client, info.ip.clone()).await?;
    let user = load_user(&s.pool, user_id).await?;
    let session = load_sessions(&s.pool, None, Some(session_id), session_id).await?.pop().ok_or_else(|| ApiError::not_found("munkamenet"))?;
    let mut res = Json(LoginResult { user, session, token: (kind == SessionKind::App).then(|| token.clone()) }).into_response();
    if kind == SessionKind::Web {
        res.headers_mut().insert(SET_COOKIE, session_cookie(&token, info.secure));
    }
    Ok(res)
}

/// Kell-e még az első admin létrehozása.
#[utoipa::path(get, path = "/api/setup", tag = "Fiók", responses((status = 200, body = SetupStatus)))]
pub async fn setup_status(State(s): State<AppState>) -> Json<SetupStatus> {
    let needed = s.auth.setup.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_some();
    Json(SetupStatus { needed })
}

/// Az első admin létrehozása a beállítókóddal (csak amíg nincs felhasználó), és belépés.
#[utoipa::path(post, path = "/api/setup", tag = "Fiók", request_body = SetupRequest,
    responses(
        (status = 201, body = LoginResult, description = "Létrejött és belépett (`web` fajtánál a token sütiben)"),
        (status = 400, body = ErrorBody, description = "Érvénytelen felhasználónév vagy túl rövid jelszó"),
        (status = 403, body = ErrorBody, description = "Hibás beállítókód"),
        (status = 409, body = ErrorBody, description = "Már van felhasználó"),
        (status = 429, body = ErrorBody, description = "Túl sok hibás próbálkozás")))]
pub async fn setup(State(s): State<AppState>, info: ClientInfo, Json(body): Json<SetupRequest>) -> ApiResult<Response> {
    let source = info.source();
    if s.auth.per_source.blocked(&source) {
        return Err(ApiError::too_many_attempts());
    }
    let code_ok = {
        let guard = s.auth.setup.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(setup) = guard.as_ref() else {
            return Err(ApiError::conflict("setup_done", "Az első admin már létrejött; jelentkezz be."));
        };
        auth::same(body.code.trim().to_lowercase().as_bytes(), setup.code.as_bytes())
    };
    if !code_ok {
        s.auth.per_source.failed(&source);
        return Err(ApiError::forbidden(
            "invalid_setup_code",
            "Hibás beállítókód. A kód a szerver naplójában és az adatmappa setup-code fájljában van.",
        ));
    }
    let username = auth::check_username(&body.username).map_err(|e| ApiError::bad_request("invalid_username", e))?;
    auth::check_password(&body.password, &username).map_err(|e| ApiError::bad_request("weak_password", e))?;
    let display_name = auth::clean_display_name(body.display_name.as_deref()).map_err(|e| ApiError::bad_request("invalid_display_name", e))?;
    let hash = auth::hash_password(body.password).await.map_err(ApiError::internal)?;

    let mut tx = s.pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(7701)").execute(&mut *tx).await?;
    let existing = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM users"#).fetch_one(&mut *tx).await?;
    if existing > 0 {
        return Err(ApiError::conflict("setup_done", "Az első admin már létrejött; jelentkezz be."));
    }
    let id = auth::insert_user(&mut *tx, &username, display_name.as_deref(), Role::Admin, &hash, false).await.map_err(ApiError::internal)?;
    tx.commit().await?;
    let done = s.auth.setup.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
    if let Some(file) = done.and_then(|d| d.file) {
        let _ = std::fs::remove_file(file);
    }
    tracing::info!("az első admin létrejött: {username}");

    let mut res = start_session(&s, id, body.kind, body.device_name, None, &info).await?;
    *res.status_mut() = StatusCode::CREATED;
    Ok(res)
}

/// Bejelentkezés. Az `app` fajta a tokent a válaszban kapja, a `web` HttpOnly sütiben.
#[utoipa::path(post, path = "/api/auth/login", tag = "Fiók", request_body = LoginRequest,
    responses(
        (status = 200, body = LoginResult),
        (status = 401, body = ErrorBody, description = "Hibás felhasználónév vagy jelszó"),
        (status = 403, body = ErrorBody, description = "A fiók le van tiltva"),
        (status = 429, body = ErrorBody, description = "Túl sok hibás próbálkozás (15 percig)")))]
pub async fn login(State(s): State<AppState>, info: ClientInfo, Json(body): Json<LoginRequest>) -> ApiResult<Response> {
    let key = auth::username_key(&body.username);
    let source = info.source();
    let account = format!("{source}|{key}");
    if s.auth.per_account.blocked(&account) || s.auth.per_source.blocked(&source) {
        return Err(ApiError::too_many_attempts());
    }
    let row = sqlx::query!("SELECT id, password_hash, disabled FROM users WHERE username_key = $1", key).fetch_optional(&s.pool).await?;
    let ok = auth::verify_password(body.password, row.as_ref().map(|r| r.password_hash.clone())).await;
    let Some(row) = row.filter(|_| ok) else {
        s.auth.per_account.failed(&account);
        s.auth.per_source.failed(&source);
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, "invalid_credentials", "Hibás felhasználónév vagy jelszó."));
    };
    s.auth.per_account.reset(&account);
    if row.disabled {
        return Err(ApiError::forbidden("account_disabled", "Ez a fiók le van tiltva; az admin engedélyezheti újra."));
    }
    start_session(&s, row.id, body.kind, body.device_name, None, &info).await
}

/// Kilépés: ez a munkamenet megszűnik (sütinél a süti is törlődik).
#[utoipa::path(post, path = "/api/auth/logout", tag = "Fiók",
    responses((status = 204), (status = 401, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn logout(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, info: ClientInfo) -> ApiResult<Response> {
    sqlx::query!("DELETE FROM sessions WHERE id = $1", me.session_id).execute(&s.pool).await?;
    s.connect.kick(me.session_id);
    let mut res = StatusCode::NO_CONTENT.into_response();
    res.headers_mut().insert(SET_COOKIE, clear_cookie(info.secure));
    Ok(res)
}

/// A bejelentkezett felhasználó és a munkamenete.
#[utoipa::path(get, path = "/api/me", tag = "Fiók",
    responses((status = 200, body = Me), (status = 401, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn me(State(s): State<AppState>, Extension(me): Extension<CurrentUser>) -> ApiResult<Json<Me>> {
    let user = load_user(&s.pool, me.id).await?;
    let session = load_sessions(&s.pool, None, Some(me.session_id), me.session_id).await?.pop().ok_or_else(ApiError::unauthorized)?;
    Ok(Json(Me { user, session }))
}

/// A saját megjelenített név módosítása.
#[utoipa::path(patch, path = "/api/me", tag = "Fiók", request_body = MeUpdate,
    responses((status = 200, body = User), (status = 400, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn update_me(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Json(body): Json<MeUpdate>) -> ApiResult<Json<User>> {
    let display_name = auth::clean_display_name(body.display_name.as_deref()).map_err(|e| ApiError::bad_request("invalid_display_name", e))?;
    sqlx::query!("UPDATE users SET display_name = $2, updated_at = now() WHERE id = $1", me.id, display_name).execute(&s.pool).await?;
    Ok(Json(load_user(&s.pool, me.id).await?))
}

/// Jelszócsere. A többi eszköz kilép, ez bejelentkezve marad; az ideiglenes jelszó jelzése
/// törlődik.
#[utoipa::path(post, path = "/api/me/password", tag = "Fiók", request_body = PasswordChange,
    responses(
        (status = 204),
        (status = 400, body = ErrorBody, description = "Hibás jelenlegi jelszó, vagy nem megfelelő új jelszó"),
        (status = 429, body = ErrorBody)),
    security(("token" = []), ("cookie" = [])))]
pub async fn change_password(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Json(body): Json<PasswordChange>) -> ApiResult<StatusCode> {
    let key = format!("jelszo|{}", me.id);
    if s.auth.per_account.blocked(&key) {
        return Err(ApiError::too_many_attempts());
    }
    let hash = sqlx::query_scalar!("SELECT password_hash FROM users WHERE id = $1", me.id).fetch_one(&s.pool).await?;
    if !auth::verify_password(body.current_password.clone(), Some(hash)).await {
        s.auth.per_account.failed(&key);
        return Err(ApiError::bad_request("wrong_password", "A jelenlegi jelszó hibás."));
    }
    s.auth.per_account.reset(&key);
    auth::check_password(&body.new_password, &me.username).map_err(|e| ApiError::bad_request("weak_password", e))?;
    if body.new_password == body.current_password {
        return Err(ApiError::bad_request("same_password", "Az új jelszó nem lehet azonos a régivel."));
    }
    let hash = auth::hash_password(body.new_password).await.map_err(ApiError::internal)?;
    let mut tx = s.pool.begin().await?;
    sqlx::query!("UPDATE users SET password_hash = $2, must_change_password = false, updated_at = now() WHERE id = $1", me.id, hash)
        .execute(&mut *tx)
        .await?;
    sqlx::query!("DELETE FROM sessions WHERE user_id = $1 AND id <> $2", me.id, me.session_id).execute(&mut *tx).await?;
    tx.commit().await?;
    s.connect.kick_user(me.id, Some(me.session_id));
    Ok(StatusCode::NO_CONTENT)
}

/// A saját bejelentkezett eszközök.
#[utoipa::path(get, path = "/api/me/sessions", tag = "Fiók",
    responses((status = 200, body = Vec<Session>)), security(("token" = []), ("cookie" = [])))]
pub async fn my_sessions(State(s): State<AppState>, Extension(me): Extension<CurrentUser>) -> ApiResult<Json<Vec<Session>>> {
    Ok(Json(load_sessions(&s.pool, Some(me.id), None, me.session_id).await?))
}

/// Egy saját eszköz kiléptetése.
#[utoipa::path(delete, path = "/api/me/sessions/{id}", tag = "Fiók",
    params(("id" = i64, Path, description = "A munkamenet azonosítója")),
    responses((status = 204), (status = 404, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn revoke_my_session(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    let deleted = sqlx::query!("DELETE FROM sessions WHERE id = $1 AND user_id = $2", id, me.id).execute(&s.pool).await?.rows_affected();
    if deleted == 0 {
        return Err(ApiError::not_found("munkamenet"));
    }
    s.connect.kick(id);
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.append(*k, HeaderValue::from_str(v).unwrap());
        }
        h
    }

    #[test]
    fn tokens_from_header_and_cookie() {
        assert_eq!(bearer(&headers(&[("authorization", "Bearer abc")])), Some("abc".into()));
        assert_eq!(bearer(&headers(&[("authorization", "bearer  abc ")])), Some("abc".into()));
        assert_eq!(bearer(&headers(&[("authorization", "Basic abc")])), None);
        assert_eq!(cookie_token(&headers(&[("cookie", "a=1; vela_session=tok; b=2")])), Some("tok".into()));
        assert_eq!(cookie_token(&headers(&[("cookie", "a=1"), ("cookie", "vela_session=x")])), Some("x".into()));
        assert_eq!(cookie_token(&headers(&[("cookie", "vela_sessionx=1; vela_session=")])), None);
    }

    #[test]
    fn origin_check() {
        assert!(!cross_origin(&headers(&[("host", "vela.local:8080")])), "nincs Origin");
        assert!(!cross_origin(&headers(&[("host", "vela.local:8080"), ("origin", "http://vela.local:8080")])));
        assert!(cross_origin(&headers(&[("host", "vela.local:8080"), ("origin", "http://gonosz.example")])));
        assert!(cross_origin(&headers(&[("host", "vela.local"), ("origin", "null")])));
        assert!(!cross_origin(&headers(&[("host", "127.0.0.1:8080"), ("x-forwarded-host", "zene.otthon"), ("origin", "https://zene.otthon")])));
    }

    #[test]
    fn cookies() {
        let c = session_cookie("tok", false);
        let c = c.to_str().unwrap();
        assert!(c.starts_with("vela_session=tok; Path=/; HttpOnly; SameSite=Strict; Max-Age=2592000"), "{c}");
        assert!(!c.contains("Secure"));
        assert!(session_cookie("tok", true).to_str().unwrap().ends_with("; Secure"));
        assert!(clear_cookie(false).to_str().unwrap().contains("Max-Age=0"));
    }
}
