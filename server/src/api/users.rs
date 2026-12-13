//! Felhasználók és bejelentkezett eszközök kezelése (csak admin).
//!
//! Új felhasználót az admin hoz létre ideiglenes jelszóval (megadja, vagy a szerver generál
//! egyet); az első belépéskor le kell cserélni. Magát senki nem tilthatja le, nem fokozhatja
//! le és nem törölheti, így mindig marad aktív admin.

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::AppState;
use super::account::{CurrentUser, Session, User, load_sessions, load_user, load_users};
use super::error::{ApiError, ApiResult, ErrorBody};
use crate::auth::{self, CreateUserError, Role};

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct NewUser {
    pub username: String,
    pub display_name: Option<String>,
    pub role: Role,
    /// Ideiglenes jelszó; ha nincs megadva, a szerver generál egyet.
    pub password: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreatedUser {
    pub user: User,
    /// A generált ideiglenes jelszó (csak ha a szerver generálta; csak most látszik).
    pub temporary_password: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UserUpdate {
    /// Üres szöveggel törlődik.
    pub display_name: Option<String>,
    pub role: Option<Role>,
    /// Letiltva nem tud belépni, és minden eszköze kilép.
    pub disabled: Option<bool>,
}

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct PasswordReset {
    /// Az új ideiglenes jelszó; ha nincs megadva, a szerver generál egyet.
    pub password: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TemporaryPassword {
    /// A generált ideiglenes jelszó (csak ha a szerver generálta).
    pub temporary_password: Option<String>,
}

fn cannot_change_self() -> ApiError {
    ApiError::conflict("cannot_change_self", "A saját fiókodat nem tilthatod le, nem fokozhatod le és nem törölheted.")
}

/// Marad-e aktív admin, ha ez a felhasználó megszűnik adminnak lenni (zárolt tranzakcióban).
async fn other_active_admin(tx: &mut sqlx::PgConnection, id: i64) -> sqlx::Result<bool> {
    sqlx::query("SELECT pg_advisory_xact_lock(7702)").execute(&mut *tx).await?;
    let n = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM users WHERE role = 'admin' AND NOT disabled AND id <> $1"#, id)
        .fetch_one(&mut *tx)
        .await?;
    Ok(n > 0)
}

fn last_admin() -> ApiError {
    ApiError::conflict("last_admin", "Ő az utolsó aktív admin; előbb adj admin jogot valaki másnak.")
}

/// A felhasználók.
#[utoipa::path(get, path = "/api/users", tag = "Felhasználók", operation_id = "list_users",
    responses((status = 200, body = Vec<User>)), security(("token" = []), ("cookie" = [])))]
pub async fn list(State(s): State<AppState>) -> ApiResult<Json<Vec<User>>> {
    Ok(Json(load_users(&s.pool, None).await?))
}

/// Új felhasználó ideiglenes jelszóval (az első belépéskor le kell cserélnie).
#[utoipa::path(post, path = "/api/users", tag = "Felhasználók", request_body = NewUser,
    responses(
        (status = 201, body = CreatedUser),
        (status = 400, body = ErrorBody, description = "Érvénytelen név vagy jelszó"),
        (status = 409, body = ErrorBody, description = "A felhasználónév foglalt")),
    security(("token" = []), ("cookie" = [])))]
pub async fn create(State(s): State<AppState>, Json(body): Json<NewUser>) -> ApiResult<(StatusCode, Json<CreatedUser>)> {
    let username = auth::check_username(&body.username).map_err(|e| ApiError::bad_request("invalid_username", e))?;
    let display_name = auth::clean_display_name(body.display_name.as_deref()).map_err(|e| ApiError::bad_request("invalid_display_name", e))?;
    if let Some(p) = &body.password {
        auth::check_password(p, &username).map_err(|e| ApiError::bad_request("weak_password", e))?;
    }
    let generated = body.password.is_none();
    let password = body.password.unwrap_or_else(auth::random_code);
    let hash = auth::hash_password(password.clone()).await.map_err(ApiError::internal)?;
    let id = match auth::insert_user(&s.pool, &username, display_name.as_deref(), body.role, &hash, true).await {
        Ok(id) => id,
        Err(CreateUserError::Taken) => return Err(ApiError::conflict("username_taken", format!("A(z) „{username}” felhasználónév foglalt."))),
        Err(CreateUserError::Db(e)) => return Err(e.into()),
    };
    tracing::info!("új felhasználó: {username} ({})", body.role.as_str());
    let user = load_user(&s.pool, id).await?;
    Ok((StatusCode::CREATED, Json(CreatedUser { user, temporary_password: generated.then_some(password) })))
}

/// Név, szerep módosítása, letiltás vagy engedélyezés.
#[utoipa::path(patch, path = "/api/users/{id}", tag = "Felhasználók", request_body = UserUpdate,
    params(("id" = i64, Path, description = "A felhasználó azonosítója")),
    responses(
        (status = 200, body = User),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody, description = "Saját magát, vagy az utolsó aktív admint nem lehet így módosítani")),
    security(("token" = []), ("cookie" = [])))]
pub async fn update(
    State(s): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<i64>,
    Json(body): Json<UserUpdate>,
) -> ApiResult<Json<User>> {
    if id == me.id && (body.role.is_some_and(|r| r != Role::Admin) || body.disabled == Some(true)) {
        return Err(cannot_change_self());
    }
    let display_name = match body.display_name.as_deref() {
        Some(d) => Some(auth::clean_display_name(Some(d)).map_err(|e| ApiError::bad_request("invalid_display_name", e))?),
        None => None,
    };
    let mut tx = s.pool.begin().await?;
    let target = sqlx::query!("SELECT role, disabled FROM users WHERE id = $1 FOR UPDATE", id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError::not_found("felhasználó"))?;
    let active_admin = target.role == "admin" && !target.disabled;
    let stays_admin = body.role.unwrap_or(Role::from_db(&target.role)) == Role::Admin && !body.disabled.unwrap_or(target.disabled);
    if active_admin && !stays_admin && !other_active_admin(&mut tx, id).await? {
        return Err(last_admin());
    }
    sqlx::query!(
        "UPDATE users SET display_name = CASE WHEN $2 THEN $3 ELSE display_name END,
                          role = COALESCE($4, role), disabled = COALESCE($5, disabled), updated_at = now()
         WHERE id = $1",
        id,
        display_name.is_some(),
        display_name.flatten(),
        body.role.map(Role::as_str),
        body.disabled
    )
    .execute(&mut *tx)
    .await?;
    if body.disabled == Some(true) {
        sqlx::query!("DELETE FROM sessions WHERE user_id = $1", id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    if body.disabled == Some(true) {
        s.connect.kick_user(id, None);
    }
    Ok(Json(load_user(&s.pool, id).await?))
}

/// Új ideiglenes jelszó (elfelejtett jelszóhoz): minden eszköze kilép, és az első belépéskor
/// le kell cserélnie.
#[utoipa::path(post, path = "/api/users/{id}/password", tag = "Felhasználók", request_body(content = Option<PasswordReset>),
    params(("id" = i64, Path, description = "A felhasználó azonosítója")),
    responses(
        (status = 200, body = TemporaryPassword),
        (status = 400, body = ErrorBody, description = "Nem megfelelő jelszó"),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody, description = "A saját jelszó a /api/me/password-del változtatható")),
    security(("token" = []), ("cookie" = [])))]
pub async fn reset_password(
    State(s): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<i64>,
    body: Option<Json<PasswordReset>>,
) -> ApiResult<Json<TemporaryPassword>> {
    if id == me.id {
        return Err(ApiError::conflict("cannot_change_self", "A saját jelszavadat a /api/me/password végponton változtasd meg."));
    }
    let user = load_user(&s.pool, id).await?;
    let password = body.map(|Json(b)| b).unwrap_or_default().password;
    if let Some(p) = &password {
        auth::check_password(p, &user.username).map_err(|e| ApiError::bad_request("weak_password", e))?;
    }
    let temporary_password = auth::set_temporary_password(&s.pool, id, password).await.map_err(ApiError::internal)?;
    s.connect.kick_user(id, None);
    tracing::info!("új ideiglenes jelszó: {}", user.username);
    Ok(Json(TemporaryPassword { temporary_password }))
}

/// Felhasználó törlése (az eszközei is kilépnek).
#[utoipa::path(delete, path = "/api/users/{id}", tag = "Felhasználók",
    params(("id" = i64, Path, description = "A felhasználó azonosítója")),
    responses(
        (status = 204),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody, description = "Saját magát, vagy az utolsó aktív admint nem lehet törölni")),
    security(("token" = []), ("cookie" = [])))]
pub async fn delete(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    if id == me.id {
        return Err(cannot_change_self());
    }
    let mut tx = s.pool.begin().await?;
    let target = sqlx::query!("SELECT role, disabled FROM users WHERE id = $1 FOR UPDATE", id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError::not_found("felhasználó"))?;
    if target.role == "admin" && !target.disabled && !other_active_admin(&mut tx, id).await? {
        return Err(last_admin());
    }
    sqlx::query!("DELETE FROM users WHERE id = $1", id).execute(&mut *tx).await?;
    tx.commit().await?;
    s.connect.kick_user(id, None);
    Ok(StatusCode::NO_CONTENT)
}

/// Minden bejelentkezett eszköz, felhasználóstul.
#[utoipa::path(get, path = "/api/sessions", tag = "Felhasználók",
    responses((status = 200, body = Vec<Session>)), security(("token" = []), ("cookie" = [])))]
pub async fn sessions(State(s): State<AppState>, Extension(me): Extension<CurrentUser>) -> ApiResult<Json<Vec<Session>>> {
    Ok(Json(load_sessions(&s.pool, None, None, me.session_id).await?))
}

/// Bármely eszköz kiléptetése.
#[utoipa::path(delete, path = "/api/sessions/{id}", tag = "Felhasználók",
    params(("id" = i64, Path, description = "A munkamenet azonosítója")),
    responses((status = 204), (status = 404, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn revoke_session(State(s): State<AppState>, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    let deleted = sqlx::query!("DELETE FROM sessions WHERE id = $1", id).execute(&s.pool).await?.rows_affected();
    if deleted == 0 {
        return Err(ApiError::not_found("munkamenet"));
    }
    s.connect.kick(id);
    Ok(StatusCode::NO_CONTENT)
}
