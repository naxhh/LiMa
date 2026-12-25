//! Signing in with a username and password, and changing it.

use axum::{
    Json,
    extract::State,
    http::{
        HeaderMap, HeaderValue, StatusCode,
        header::{RETRY_AFTER, SET_COOKIE, USER_AGENT},
    },
    response::{IntoResponse, Response},
};
use lima_db::queries::{sessions, users};
use serde::Deserialize;
use time::OffsetDateTime;
use utoipa::ToSchema;

use super::{UserResponse, db_error};
use crate::auth::{ClientIp, CurrentUser, password, session};
use crate::backups::now;
use crate::models::http_error::{ApiErrorBody, ApiErrorResponse};
use crate::routes::preferences;
use crate::state::AppState;

const AUTH_METHOD: &str = "password";
/// Longest username the login accepts (accounts are created with at most 32), and the largest
/// login request body. Without them an anonymous client could store megabytes per request in
/// the login throttle.
const MAX_USERNAME_CHARS: usize = 128;
pub const LOGIN_BODY_LIMIT: usize = 8 * 1024;

#[derive(Deserialize, ToSchema)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

fn invalid_credentials() -> ApiErrorResponse {
    ApiErrorResponse::new(
        StatusCode::UNAUTHORIZED,
        "invalid_credentials",
        "Wrong username or password",
    )
}

fn too_many_attempts(wait: std::time::Duration) -> Response {
    let seconds = wait.as_secs().max(1);
    let mut res = ApiErrorResponse::new(
        StatusCode::TOO_MANY_REQUESTS,
        "too_many_attempts",
        "Too many failed attempts, try again later",
    )
    .with_details(serde_json::json!({ "retry_after_seconds": seconds }))
    .into_response();
    res.headers_mut()
        .insert(RETRY_AFTER, HeaderValue::from(seconds));
    res
}

#[utoipa::path(
    post,
    path = "/api/auth/login",
    tag = "Auth",
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Signed in: the session cookie is set", body = UserResponse),
        (status = 401, description = "Wrong username or password, or the account is disabled", body = ApiErrorBody),
        (status = 429, description = "Too many failed attempts", body = ApiErrorBody),
    )
)]
pub async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Json(body): Json<LoginRequest>,
) -> Result<Response, ApiErrorResponse> {
    let pool = state.db.pool();
    let username = body.username.trim();
    if username.chars().count() > MAX_USERNAME_CHARS {
        // No account has a name this long, and it is never remembered by the throttle. The
        // dummy hash keeps the time the same as for any other wrong login.
        if body.password.len() <= password::MAX_BYTES {
            password::verify_async(body.password, state.auth.dummy_hash.to_string()).await;
        }
        return Err(invalid_credentials());
    }
    if let Some(wait) = state.auth.throttle.locked_for(username, &ip) {
        return Ok(too_many_attempts(wait));
    }

    // Unknown, disabled and password-less users are checked against a dummy hash, so the
    // time taken doesn't say whether the username exists.
    let user = users::find_by_username(pool, username)
        .await
        .map_err(db_error)?;
    let stored = user
        .as_ref()
        .filter(|u| !u.disabled)
        .and_then(|u| u.password_hash.clone());
    let known = stored.is_some();
    let phc = stored.unwrap_or_else(|| state.auth.dummy_hash.to_string());
    let verified = body.password.len() <= password::MAX_BYTES
        && password::verify_async(body.password, phc).await;

    let Some(user) = user.filter(|_| known && verified) else {
        state.auth.throttle.record_failure(username, &ip);
        return Err(invalid_credentials());
    };
    state.auth.throttle.record_success(username, &ip);

    let now_time = OffsetDateTime::now_utc();
    let token = session::new_token();
    let user_agent = headers
        .get(USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.chars().take(255).collect::<String>());
    // Expired sessions are cleaned up here, on the way in.
    sessions::delete_expired(pool, &now())
        .await
        .map_err(db_error)?;
    sessions::create(
        pool,
        sessions::NewSession {
            id: &session::token_id(&token),
            user_id: &user.id,
            auth_method: AUTH_METHOD,
            now: &now(),
            expires_at: &session::expiry_from(now_time),
            user_agent: user_agent.as_deref(),
            ip: Some(&ip),
        },
    )
    .await
    .map_err(db_error)?;

    let preferences = preferences::load(&state, &user.id).await?;
    let user = session::current_user(user, session::token_id(&token));
    let response = UserResponse::new(&user, preferences);
    let cookie =
        HeaderValue::from_str(&session::set_cookie(&token, session::is_https(&headers))).unwrap();
    Ok(([(SET_COOKIE, cookie)], Json(response)).into_response())
}

#[derive(Deserialize, ToSchema)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    /// At least 10 characters.
    pub new_password: String,
}

#[utoipa::path(
    post,
    path = "/api/auth/change-password",
    tag = "Auth",
    request_body = ChangePasswordRequest,
    responses(
        (status = 204, description = "Password changed; the user's other sessions are signed out"),
        (status = 400, description = "The current password is wrong, or the new one is too short or the same", body = ApiErrorBody),
        (status = 401, description = "Not signed in", body = ApiErrorBody),
    )
)]
pub async fn change_password(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(body): Json<ChangePasswordRequest>,
) -> Result<StatusCode, ApiErrorResponse> {
    let pool = state.db.pool();
    let row = users::find_by_id(pool, &user.id)
        .await
        .map_err(db_error)?
        .ok_or_else(crate::auth::unauthenticated)?;
    let current_ok = match row.password_hash {
        Some(phc) if body.current_password.len() <= password::MAX_BYTES => {
            password::verify_async(body.current_password.clone(), phc).await
        }
        _ => false,
    };
    if !current_ok {
        return Err(ApiErrorResponse::new(
            StatusCode::BAD_REQUEST,
            "invalid_current_password",
            "The current password is wrong",
        ));
    }
    if let Err(e) = password::validate(&body.new_password) {
        let (code, message) = match e {
            password::PasswordError::TooShort => (
                "password_too_short",
                "The new password needs at least 10 characters",
            ),
            password::PasswordError::TooLong => {
                ("password_too_long", "The new password is too long")
            }
        };
        return Err(ApiErrorResponse::new(
            StatusCode::BAD_REQUEST,
            code,
            message,
        ));
    }
    if body.new_password == body.current_password {
        return Err(ApiErrorResponse::new(
            StatusCode::BAD_REQUEST,
            "password_unchanged",
            "Choose a different password",
        ));
    }

    let hash = password::hash_async(body.new_password)
        .await
        .map_err(db_error)?;
    users::set_password(pool, &user.id, &hash, false, &now())
        .await
        .map_err(db_error)?;
    sessions::delete_for_user(pool, &user.id, Some(&user.session_id))
        .await
        .map_err(db_error)?;
    Ok(StatusCode::NO_CONTENT)
}
