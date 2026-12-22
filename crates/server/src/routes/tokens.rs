//! `/api/tokens`: API tokens for the browser extension and scripts. Everyone signed in may
//! have their own; admins can also list and revoke anyone's. Managing tokens needs a
//! browser session: a token can't create or revoke tokens.

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use lima_db::queries::{api_tokens, users};
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};
use utoipa::ToSchema;

use super::auth::db_error;
use crate::auth::{CurrentUser, Role, session, token};
use crate::backups::now;
use crate::models::http_error::{ApiErrorBody, ApiErrorResponse};
use crate::state::AppState;

const NAME_MAX: usize = 64;
const EXPIRY_MAX_DAYS: i64 = 3650;

#[derive(Serialize, ToSchema)]
pub struct TokenResponse {
    pub id: String,
    pub name: String,
    /// The first characters of the token, to tell tokens apart. The token itself is never shown again.
    pub hint: String,
    pub created_at: String,
    /// The last time it was used (updated at most every 10 minutes).
    pub last_used_at: Option<String>,
    /// `None`: it never expires.
    pub expires_at: Option<String>,
    /// Past its expiry: it no longer works, and stays listed until revoked.
    pub expired: bool,
}

impl From<api_tokens::TokenRow> for TokenResponse {
    fn from(t: api_tokens::TokenRow) -> Self {
        let expired = t
            .expires_at
            .as_deref()
            .is_some_and(|at| at <= session::format(OffsetDateTime::now_utc()).as_str());
        Self {
            id: t.id,
            name: t.name,
            hint: t.hint,
            created_at: t.created_at,
            last_used_at: t.last_used_at,
            expires_at: t.expires_at,
            expired,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ListTokensResponse {
    pub items: Vec<TokenResponse>,
}

#[derive(Deserialize, ToSchema)]
pub struct CreateTokenRequest {
    /// What the token is for, 1 to 64 characters (for example "Browser extension").
    pub name: String,
    /// Days until it stops working, 1 to 3650. Leave out for a token that never expires.
    pub expires_in_days: Option<i64>,
}

#[derive(Serialize, ToSchema)]
pub struct CreateTokenResponse {
    /// The token. Shown only in this response: it is stored hashed and can't be read again.
    pub token: String,
    pub item: TokenResponse,
}

fn not_found() -> ApiErrorResponse {
    ApiErrorResponse::new(StatusCode::NOT_FOUND, "token_not_found", "Token not found")
}

#[utoipa::path(
    get,
    path = "/api/tokens",
    tag = "Tokens",
    responses(
        (status = 200, description = "Your tokens, newest first (never the token values)", body = ListTokensResponse),
        (status = 403, description = "Made with an API token: tokens are managed from a browser session (code session_required)", body = ApiErrorBody),
    )
)]
pub async fn list_tokens(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<ListTokensResponse>, ApiErrorResponse> {
    user.require_session()?;
    let rows = api_tokens::list_for_user(state.db.pool(), &user.id)
        .await
        .map_err(db_error)?;
    Ok(Json(ListTokensResponse {
        items: rows.into_iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/api/tokens",
    tag = "Tokens",
    request_body = CreateTokenRequest,
    responses(
        (status = 201, description = "Created. The token is in this response only.", body = CreateTokenResponse),
        (status = 400, description = "Invalid name (code invalid_token_name) or expiry (code invalid_expiry)", body = ApiErrorBody),
        (status = 403, description = "Made with an API token (code session_required)", body = ApiErrorBody),
        (status = 409, description = "The user has 25 tokens already (code too_many_tokens)", body = ApiErrorBody),
    )
)]
pub async fn create_token(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(body): Json<CreateTokenRequest>,
) -> Result<(StatusCode, Json<CreateTokenResponse>), ApiErrorResponse> {
    user.require_session()?;
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > NAME_MAX || name.chars().any(char::is_control) {
        return Err(ApiErrorResponse::new(
            StatusCode::BAD_REQUEST,
            "invalid_token_name",
            "Give the token a name of 1 to 64 characters",
        ));
    }
    let expires_at = match body.expires_in_days {
        None => None,
        Some(days) if (1..=EXPIRY_MAX_DAYS).contains(&days) => Some(session::format(
            OffsetDateTime::now_utc() + Duration::days(days),
        )),
        Some(_) => {
            return Err(ApiErrorResponse::new(
                StatusCode::BAD_REQUEST,
                "invalid_expiry",
                "The expiry is 1 to 3650 days",
            ));
        }
    };

    let plain = token::generate();
    let id = uuid::Uuid::new_v4().to_string();
    let now = now();
    let hint = token::hint(&plain);
    let new = api_tokens::NewToken {
        id: &id,
        user_id: &user.id,
        name,
        token_hash: &token::hash(&plain),
        hint: &hint,
        now: &now,
        expires_at: expires_at.as_deref(),
    };
    if !api_tokens::create(state.db.pool(), new, token::MAX_PER_USER)
        .await
        .map_err(db_error)?
    {
        return Err(ApiErrorResponse::new(
            StatusCode::CONFLICT,
            "too_many_tokens",
            "You have too many API tokens: revoke one first",
        ));
    }
    let item = api_tokens::find(state.db.pool(), &id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    Ok((
        StatusCode::CREATED,
        Json(CreateTokenResponse {
            token: plain,
            item: item.into(),
        }),
    ))
}

#[utoipa::path(
    delete,
    path = "/api/tokens/{token_id}",
    tag = "Tokens",
    params(("token_id" = String, Path, description = "Token id")),
    responses(
        (status = 204, description = "Revoked: it stops working at once. Admins can revoke any token."),
        (status = 403, description = "Made with an API token (code session_required)", body = ApiErrorBody),
        (status = 404, description = "No such token, or it is someone else's and you are not an admin", body = ApiErrorBody),
    )
)]
pub async fn revoke_token(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(token_id): Path<String>,
) -> Result<StatusCode, ApiErrorResponse> {
    user.require_session()?;
    let pool = state.db.pool();
    let row = api_tokens::find(pool, &token_id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if row.user_id != user.id && user.role != Role::Admin {
        return Err(not_found());
    }
    api_tokens::delete(pool, &token_id)
        .await
        .map_err(db_error)?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/api/users/{user_id}/tokens",
    tag = "Users",
    params(("user_id" = String, Path, description = "User id")),
    responses(
        (status = 200, description = "The user's tokens, newest first (never the token values)", body = ListTokensResponse),
        (status = 403, description = "Admins only, from a browser session", body = ApiErrorBody),
        (status = 404, description = "No such user", body = ApiErrorBody),
    )
)]
pub async fn list_user_tokens(
    State(state): State<AppState>,
    admin: CurrentUser,
    Path(user_id): Path<String>,
) -> Result<Json<ListTokensResponse>, ApiErrorResponse> {
    admin.require_session()?;
    let pool = state.db.pool();
    users::find_by_id(pool, &user_id)
        .await
        .map_err(db_error)?
        .ok_or_else(|| {
            ApiErrorResponse::new(StatusCode::NOT_FOUND, "user_not_found", "User not found")
        })?;
    let rows = api_tokens::list_for_user(pool, &user_id)
        .await
        .map_err(db_error)?;
    Ok(Json(ListTokensResponse {
        items: rows.into_iter().map(Into::into).collect(),
    }))
}
