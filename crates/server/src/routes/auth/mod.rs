//! `/api/auth/*`: who you are and how you sign in. Password sign-in lives in `password`;
//! other providers (OIDC) get their own module and routes beside it.

pub mod password;

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header::SET_COOKIE},
    response::{IntoResponse, Response},
};
use lima_db::queries::users::UserRow;
use serde::Serialize;
use utoipa::ToSchema;

use crate::auth::{CurrentUser, Role, session, unauthenticated};
use crate::models::http_error::{ApiErrorBody, ApiErrorResponse};
use crate::state::AppState;

pub(crate) fn db_error(e: impl ToString) -> ApiErrorResponse {
    ApiErrorResponse::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "db_failure",
        "Database failure",
    )
    .with_cause(&e.to_string())
}

#[derive(Serialize, ToSchema)]
pub struct UserResponse {
    pub id: String,
    pub username: String,
    pub email: Option<String>,
    pub role: Role,
    /// The user must change their password before using anything else.
    pub must_change_password: bool,
}

impl From<&CurrentUser> for UserResponse {
    fn from(u: &CurrentUser) -> Self {
        Self {
            id: u.id.clone(),
            username: u.username.clone(),
            email: u.email.clone(),
            role: u.role,
            must_change_password: u.must_change_password,
        }
    }
}

impl From<&UserRow> for UserResponse {
    fn from(u: &UserRow) -> Self {
        Self {
            id: u.id.clone(),
            username: u.username.clone(),
            email: u.email.clone(),
            role: Role::from_db(&u.role),
            must_change_password: u.must_change_password,
        }
    }
}

#[utoipa::path(
    get,
    path = "/api/auth/me",
    tag = "Auth",
    responses(
        (status = 200, description = "The signed-in user", body = UserResponse),
        (status = 401, description = "Not signed in", body = ApiErrorBody),
    )
)]
pub async fn me(
    user: Result<CurrentUser, ApiErrorResponse>,
) -> Result<Json<UserResponse>, ApiErrorResponse> {
    let user = user.map_err(|_| unauthenticated())?;
    Ok(Json(UserResponse::from(&user)))
}

#[utoipa::path(
    post,
    path = "/api/auth/logout",
    tag = "Auth",
    responses((status = 204, description = "Signed out (also when there was no session)"))
)]
pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiErrorResponse> {
    if let Some(token) = session::token_from_headers(&headers) {
        lima_db::queries::sessions::delete(state.db.pool(), &session::token_id(&token))
            .await
            .map_err(db_error)?;
    }
    let cookie =
        HeaderValue::from_str(&session::clear_cookie(session::is_https(&headers))).unwrap();
    Ok((StatusCode::NO_CONTENT, [(SET_COOKIE, cookie)]).into_response())
}
