//! `/api/users`: user management, admins only (the route group sets that).
//!
//! Users are never deleted, only disabled. The last active admin can't be disabled or
//! demoted, and an admin can't do either to themselves.

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use lima_db::queries::{sessions, users};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::auth::db_error;
use crate::auth::{CurrentUser, Role, password};
use crate::backups::now;
use crate::models::http_error::{ApiErrorBody, ApiErrorResponse};
use crate::state::AppState;

const USERNAME_MIN: usize = 3;
const USERNAME_MAX: usize = 32;

#[derive(Serialize, ToSchema)]
pub struct UserSummaryResponse {
    pub id: String,
    pub username: String,
    pub email: Option<String>,
    pub role: Role,
    /// A disabled user can't sign in, and their sessions are gone.
    pub disabled: bool,
    pub must_change_password: bool,
    pub created_at: String,
    /// Sessions that haven't expired.
    pub active_sessions: i64,
    /// The last time one of them was used.
    pub last_seen_at: Option<String>,
}

impl From<users::UserSummary> for UserSummaryResponse {
    fn from(u: users::UserSummary) -> Self {
        Self {
            role: Role::from_db(&u.role),
            id: u.id,
            username: u.username,
            email: u.email,
            disabled: u.disabled,
            must_change_password: u.must_change_password,
            created_at: u.created_at,
            active_sessions: u.active_sessions,
            last_seen_at: u.last_seen_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ListUsersResponse {
    pub items: Vec<UserSummaryResponse>,
}

#[derive(Deserialize, ToSchema)]
pub struct CreateUserRequest {
    /// 3 to 32 characters from `a-z 0-9 . _ -`; capitals are lowercased. Case-insensitive unique.
    pub username: String,
    pub role: Role,
}

#[derive(Serialize, ToSchema)]
pub struct CreateUserResponse {
    pub user: UserSummaryResponse,
    /// Shown this once and never stored in the clear: the user must change it at first sign in.
    pub temporary_password: String,
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateUserRequest {
    pub role: Option<Role>,
    pub disabled: Option<bool>,
}

#[derive(Serialize, ToSchema)]
pub struct RevokeSessionsResponse {
    /// Sessions removed.
    pub revoked: u64,
}

/// The username as stored (trimmed, lowercase), or why it isn't allowed.
fn valid_username(raw: &str) -> Result<String, ApiErrorResponse> {
    let name = raw.trim().to_lowercase();
    let ok_chars = name
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'));
    if !(USERNAME_MIN..=USERNAME_MAX).contains(&name.chars().count()) || !ok_chars {
        return Err(ApiErrorResponse::new(
            StatusCode::BAD_REQUEST,
            "invalid_username",
            "Usernames are 3 to 32 characters: letters, digits, dots, dashes and underscores",
        ));
    }
    Ok(name)
}

fn not_found() -> ApiErrorResponse {
    ApiErrorResponse::new(StatusCode::NOT_FOUND, "user_not_found", "User not found")
}

#[utoipa::path(
    get,
    path = "/api/users",
    tag = "Users",
    responses(
        (status = 200, description = "Every user, admins first", body = ListUsersResponse),
        (status = 403, description = "Admins only", body = ApiErrorBody),
    )
)]
pub async fn list_users(
    State(state): State<AppState>,
) -> Result<Json<ListUsersResponse>, ApiErrorResponse> {
    let rows = users::list(state.db.pool(), &now())
        .await
        .map_err(db_error)?;
    Ok(Json(ListUsersResponse {
        items: rows.into_iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/api/users",
    tag = "Users",
    request_body = CreateUserRequest,
    responses(
        (status = 201, description = "Created with a random temporary password, returned only in this response", body = CreateUserResponse),
        (status = 400, description = "Invalid username (code invalid_username)", body = ApiErrorBody),
        (status = 403, description = "Admins only", body = ApiErrorBody),
        (status = 409, description = "The username is taken (code username_taken)", body = ApiErrorBody),
    )
)]
pub async fn create_user(
    State(state): State<AppState>,
    Json(body): Json<CreateUserRequest>,
) -> Result<(StatusCode, Json<CreateUserResponse>), ApiErrorResponse> {
    let pool = state.db.pool();
    let username = valid_username(&body.username)?;
    let temporary_password = password::generate();
    let hash = password::hash_async(temporary_password.clone())
        .await
        .map_err(db_error)?;
    let id = uuid::Uuid::new_v4().to_string();
    let now = now();
    if !users::create(pool, &id, &username, body.role.as_str(), &hash, &now)
        .await
        .map_err(db_error)?
    {
        return Err(ApiErrorResponse::new(
            StatusCode::CONFLICT,
            "username_taken",
            "That username is already taken",
        ));
    }
    let user = users::summary(pool, &id, &now)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    Ok((
        StatusCode::CREATED,
        Json(CreateUserResponse {
            user: user.into(),
            temporary_password,
        }),
    ))
}

#[utoipa::path(
    patch,
    path = "/api/users/{user_id}",
    tag = "Users",
    params(("user_id" = String, Path, description = "User id")),
    request_body = UpdateUserRequest,
    responses(
        (status = 200, description = "Updated. Disabling a user signs them out everywhere.", body = UserSummaryResponse),
        (status = 403, description = "Admins only", body = ApiErrorBody),
        (status = 404, description = "No such user", body = ApiErrorBody),
        (status = 409, description = "The change would leave no active admin (code last_admin), or an admin is disabling or demoting themselves (code cannot_change_self)", body = ApiErrorBody),
    )
)]
pub async fn update_user(
    State(state): State<AppState>,
    admin: CurrentUser,
    Path(user_id): Path<String>,
    Json(body): Json<UpdateUserRequest>,
) -> Result<Json<UserSummaryResponse>, ApiErrorResponse> {
    let pool = state.db.pool();
    let row = users::find_by_id(pool, &user_id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let role = body.role.unwrap_or_else(|| Role::from_db(&row.role));
    let disabled = body.disabled.unwrap_or(row.disabled);
    if user_id == admin.id && (disabled || role != Role::Admin) {
        return Err(ApiErrorResponse::new(
            StatusCode::CONFLICT,
            "cannot_change_self",
            "You can't disable or demote yourself; ask another admin",
        ));
    }
    match users::set_role_and_disabled(pool, &user_id, role.as_str(), disabled, &now())
        .await
        .map_err(db_error)?
    {
        users::Updated::Done => {}
        users::Updated::LastAdmin => {
            return Err(ApiErrorResponse::new(
                StatusCode::CONFLICT,
                "last_admin",
                "There must be at least one active admin",
            ));
        }
        users::Updated::NotFound => return Err(not_found()),
    }
    let user = users::summary(pool, &user_id, &now())
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    Ok(Json(user.into()))
}

#[utoipa::path(
    post,
    path = "/api/users/{user_id}/revoke-sessions",
    tag = "Users",
    params(("user_id" = String, Path, description = "User id")),
    responses(
        (status = 200, description = "The user is signed out everywhere (for yourself: everywhere but here)", body = RevokeSessionsResponse),
        (status = 403, description = "Admins only", body = ApiErrorBody),
        (status = 404, description = "No such user", body = ApiErrorBody),
    )
)]
pub async fn revoke_sessions(
    State(state): State<AppState>,
    admin: CurrentUser,
    Path(user_id): Path<String>,
) -> Result<Json<RevokeSessionsResponse>, ApiErrorResponse> {
    let pool = state.db.pool();
    users::find_by_id(pool, &user_id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let keep = (user_id == admin.id).then_some(admin.session_id.as_str());
    let revoked = sessions::delete_for_user(pool, &user_id, keep)
        .await
        .map_err(db_error)?;
    Ok(Json(RevokeSessionsResponse { revoked }))
}

#[cfg(test)]
mod tests {
    use super::valid_username;

    #[test]
    fn username_rules() {
        assert_eq!(valid_username("  Ana.Lopez_1 ").unwrap(), "ana.lopez_1");
        assert!(valid_username("abc").is_ok());
        assert!(valid_username(&"a".repeat(32)).is_ok());
        for bad in [
            "ab",
            "",
            &"a".repeat(33),
            "has space",
            "ñandú",
            "a/b",
            "a@b",
            "ab\n",
        ] {
            assert!(valid_username(bad).is_err(), "{bad:?}");
        }
    }
}
