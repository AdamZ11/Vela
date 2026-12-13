//! Párosítás: belépés jelszó nélkül egy bejelentkezett eszköz segítségével (QR-kód vagy 6 jegyű
//! kód). A működése: [`crate::pair`].

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::AppState;
use super::account::{ClientInfo, CurrentUser, LoginResult, device_label, start_session};
use super::error::{ApiError, ApiResult, ErrorBody};
use crate::auth::SessionKind;
use crate::pair::{Claim, GrantState, PairError};

impl From<PairError> for ApiError {
    fn from(e: PairError) -> Self {
        match e {
            PairError::Invalid => ApiError::new(StatusCode::NOT_FOUND, "invalid_pair_code", e.to_string()),
            PairError::Busy => ApiError::new(StatusCode::TOO_MANY_REQUESTS, "pairing_busy", e.to_string()),
        }
    }
}

/// Egy kiadott párosítási kód (a QR-kód is ezt viszi).
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PairCode {
    /// 6 számjegy; megjelenítéskor hármasával tagolható („482 913”).
    pub code: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum PairGrantState {
    /// Még senki nem lépett be vele.
    Pending,
    /// Beléptek vele (`deviceName`).
    Used,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PairGrantStatus {
    pub status: PairGrantState,
    /// A belépett eszköz neve.
    pub device_name: Option<String>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PairRedeem {
    /// A beolvasott vagy begépelt kód (a szóközök és kötőjelek nem számítanak).
    pub code: String,
    /// Az új eszköz neve a listákban (pl. „Pixel 8”).
    pub device_name: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PairRequestCreate {
    /// Ez az eszköz így jelenik meg a jóváhagyáskor és az eszközlistában.
    pub device_name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PairRequestCreated {
    /// Ezt mutatja az eszköz (QR-kódként és számjegyekkel).
    pub code: String,
    /// Ezzel kérdezheti az állapotot; csak az eszköz tudja, ne jelenjen meg.
    pub secret: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PairClaim {
    pub code: String,
    pub secret: String,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PairPending {
    /// Mindig `pending`: még nem hagyták jóvá.
    pub status: String,
    pub expires_at: DateTime<Utc>,
}

/// A jóváhagyásra váró eszköz adatai.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PairRequestInfo {
    pub device_name: String,
    /// A kliens leírása (User-Agent).
    pub client: Option<String>,
    pub expires_at: DateTime<Utc>,
}

async fn ensure_active(s: &AppState, user_id: i64) -> ApiResult<()> {
    let disabled = sqlx::query_scalar!("SELECT disabled FROM users WHERE id = $1", user_id).fetch_optional(&s.pool).await?;
    match disabled {
        Some(false) => Ok(()),
        Some(true) => Err(ApiError::forbidden("account_disabled", "Ez a fiók le van tiltva; az admin engedélyezheti újra.")),
        None => Err(PairError::Invalid.into()),
    }
}

/// Kód adása: egy másik eszköz ezzel a kóddal ugyanebbe a fiókba léphet be (egyszer, 2 percig).
#[utoipa::path(post, path = "/api/pair/grants", tag = "Párosítás", operation_id = "create_pair_grant",
    responses((status = 201, body = PairCode), (status = 429, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn create_grant(State(s): State<AppState>, Extension(me): Extension<CurrentUser>) -> ApiResult<(StatusCode, Json<PairCode>)> {
    let c = s.pairing.grant(me.id)?;
    Ok((StatusCode::CREATED, Json(PairCode { code: c.code, expires_at: c.expires_at })))
}

/// A kiadott kód állapota: beléptek-e már vele (a kódot mutató eszköz ebből tudja, mikor
/// zárhatja be).
#[utoipa::path(get, path = "/api/pair/grants/{code}", tag = "Párosítás", operation_id = "get_pair_grant",
    params(("code" = String, Path, description = "A kiadott kód")),
    responses((status = 200, body = PairGrantStatus), (status = 404, body = ErrorBody, description = "Nincs ilyen, vagy lejárt")),
    security(("token" = []), ("cookie" = [])))]
pub async fn grant_status(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Path(code): Path<String>) -> ApiResult<Json<PairGrantStatus>> {
    let (state, expires_at) = s.pairing.grant_state(&code, me.id).ok_or(PairError::Invalid)?;
    Ok(Json(match state {
        GrantState::Pending => PairGrantStatus { status: PairGrantState::Pending, device_name: None, expires_at },
        GrantState::Used(device) => PairGrantStatus { status: PairGrantState::Used, device_name: Some(device), expires_at },
    }))
}

/// Belépés egy bejelentkezett eszköz kódjával. A válasz ugyanaz, mint jelszavas belépésnél
/// (`app` munkamenet, a token a válaszban).
#[utoipa::path(post, path = "/api/pair/redeem", tag = "Párosítás", operation_id = "redeem_pair_code", request_body = PairRedeem,
    responses(
        (status = 200, body = LoginResult),
        (status = 404, body = ErrorBody, description = "A kód hibás vagy lejárt"),
        (status = 429, body = ErrorBody, description = "Túl sok hibás próbálkozás")))]
pub async fn redeem(State(s): State<AppState>, info: ClientInfo, Json(body): Json<PairRedeem>) -> ApiResult<Response> {
    let source = info.source();
    if s.auth.per_source.blocked(&source) {
        return Err(ApiError::too_many_attempts());
    }
    let device = device_label(body.device_name.as_deref(), SessionKind::App);
    let user_id = match s.pairing.redeem(&body.code, &device) {
        Ok(id) => id,
        Err(e) => {
            s.auth.per_source.failed(&source);
            return Err(e.into());
        }
    };
    ensure_active(&s, user_id).await?;
    start_session(&s, user_id, SessionKind::App, Some(device), None, &info).await
}

/// Kód kérése a belépéshez (az új eszköz hívja, bejelentkezés nélkül). A kódot egy bejelentkezett
/// eszköz hagyja jóvá; addig az új eszköz a `/api/pair/requests/claim` címen kérdezget.
#[utoipa::path(post, path = "/api/pair/requests", tag = "Párosítás", operation_id = "create_pair_request", request_body = PairRequestCreate,
    responses((status = 201, body = PairRequestCreated), (status = 429, body = ErrorBody, description = "Túl sok függő kérés")))]
pub async fn create_request(State(s): State<AppState>, info: ClientInfo, Json(body): Json<PairRequestCreate>) -> ApiResult<(StatusCode, Json<PairRequestCreated>)> {
    let device = device_label(body.device_name.as_deref(), SessionKind::App);
    let (c, secret) = s.pairing.request(&device, info.user_agent.clone(), &info.source())?;
    Ok((StatusCode::CREATED, Json(PairRequestCreated { code: c.code, secret, expires_at: c.expires_at })))
}

/// A kódkérő eszköz kérdése. Jóváhagyás után egyszer adja vissza a munkamenetet (mint a
/// belépés); addig `202`.
#[utoipa::path(post, path = "/api/pair/requests/claim", tag = "Párosítás", operation_id = "claim_pair_request", request_body = PairClaim,
    responses(
        (status = 200, body = LoginResult, description = "Jóváhagyták: belépett"),
        (status = 202, body = PairPending, description = "Még vár a jóváhagyásra"),
        (status = 403, body = ErrorBody, description = "Elutasították"),
        (status = 404, body = ErrorBody, description = "Lejárt, vagy hibás a kód vagy a titok")))]
pub async fn claim(State(s): State<AppState>, info: ClientInfo, Json(body): Json<PairClaim>) -> ApiResult<Response> {
    match s.pairing.claim(&body.code, &body.secret) {
        Claim::Pending(expires_at) => Ok((StatusCode::ACCEPTED, Json(PairPending { status: "pending".into(), expires_at })).into_response()),
        Claim::Rejected => Err(ApiError::forbidden("pairing_rejected", "A párosítást elutasították.")),
        Claim::Invalid => Err(PairError::Invalid.into()),
        Claim::Approved { user_id, device_name, client } => {
            ensure_active(&s, user_id).await?;
            start_session(&s, user_id, SessionKind::App, Some(device_name), client.as_deref(), &info).await
        }
    }
}

fn check_code_attempt(s: &AppState, me: &CurrentUser, found: bool) -> ApiResult<()> {
    let key = format!("parositas|{}", me.id);
    if s.auth.per_account.blocked(&key) {
        return Err(ApiError::too_many_attempts());
    }
    if !found {
        s.auth.per_account.failed(&key);
        return Err(PairError::Invalid.into());
    }
    Ok(())
}

/// A jóváhagyásra váró eszköz adatai (a beolvasott kód alapján), hogy a felhasználó lássa,
/// mit enged be.
#[utoipa::path(get, path = "/api/pair/requests/{code}", tag = "Párosítás", operation_id = "get_pair_request",
    params(("code" = String, Path, description = "A másik eszközön látható kód")),
    responses((status = 200, body = PairRequestInfo), (status = 404, body = ErrorBody), (status = 429, body = ErrorBody)),
    security(("token" = []), ("cookie" = [])))]
pub async fn request_info(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Path(code): Path<String>) -> ApiResult<Json<PairRequestInfo>> {
    let found = s.pairing.request_info(&code);
    check_code_attempt(&s, &me, found.is_some())?;
    let r = found.ok_or(PairError::Invalid)?;
    Ok(Json(PairRequestInfo { device_name: r.device_name, client: r.client, expires_at: r.expires_at }))
}

async fn decide(s: &AppState, me: &CurrentUser, code: &str, approve: bool) -> ApiResult<StatusCode> {
    let result = s.pairing.decide(code, me.id, approve);
    check_code_attempt(s, me, result.is_ok())?;
    if approve {
        tracing::info!("párosítás jóváhagyva: {} új eszközt engedett be", me.username);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Jóváhagyás: a kódot mutató eszköz ezzel a fiókkal belép.
#[utoipa::path(post, path = "/api/pair/requests/{code}/approve", tag = "Párosítás", operation_id = "approve_pair_request",
    params(("code" = String, Path, description = "A másik eszközön látható kód")),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 429, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn approve(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Path(code): Path<String>) -> ApiResult<StatusCode> {
    decide(&s, &me, &code, true).await
}

/// Elutasítás.
#[utoipa::path(post, path = "/api/pair/requests/{code}/reject", tag = "Párosítás", operation_id = "reject_pair_request",
    params(("code" = String, Path, description = "A másik eszközön látható kód")),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 429, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn reject(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Path(code): Path<String>) -> ApiResult<StatusCode> {
    decide(&s, &me, &code, false).await
}
