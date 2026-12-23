//! The tokens a user keeps for the sites LiMa imports from (Bambu for MakerWorld, Thingiverse,
//! Printables), so their imports and their collections' syncs download with their own account.
//!
//! The values never leave the server: the API only says whether a token is set, when it
//! expires (when it carries a date) and its last characters.

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use lima_db::queries::collection_sources as db;
use lima_importers::bambu;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::auth::CurrentUser;
use crate::collection_sync::BAMBU_TOKEN;
use crate::models::http_error::{ApiErrorBody, ApiErrorResponse};
use crate::routes::bambu as bambu_routes;
use crate::routes::imports::{now_rfc3339, printables_token_from_headers};
use crate::state::AppState;

/// `integration_tokens` names.
pub const THINGIVERSE_TOKEN: &str = "thingiverse";
pub const PRINTABLES_TOKEN: &str = "printables";

/// The credentials one import or sync goes by. `owner` is the user the stored ones belong to,
/// so a token a site refuses can be dropped from their account.
#[derive(Debug, Clone, Default)]
pub struct TokenSet {
    pub owner: Option<String>,
    pub bambu: Option<String>,
    pub printables: Option<String>,
    pub thingiverse: Option<String>,
}

pub fn db_error(e: sqlx::Error) -> ApiErrorResponse {
    ApiErrorResponse::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "db_failure",
        "Database failure",
    )
    .with_cause(&e.to_string())
}

/// The token the server keeps for this user.
pub async fn stored(state: &AppState, user_id: &str, name: &str) -> Option<String> {
    db::token(state.db.pool(), user_id, name)
        .await
        .ok()
        .flatten()
}

/// Drops a stored token once its site has refused it, so nothing keeps trying it and the UI
/// asks for a new one. A token saved since is left alone.
pub async fn forget_rejected(state: &AppState, user_id: &str, name: &str, token: &str) {
    if let Err(e) = db::delete_token_if(state.db.pool(), user_id, name, token).await {
        tracing::warn!("Could not drop the rejected {name} token: {e}");
    }
}

/// The Printables token a user's request goes by: the one it carries, else the one the server
/// keeps for them.
pub async fn request_printables_token(
    state: &AppState,
    user_id: &str,
    headers: &HeaderMap,
) -> Option<String> {
    match printables_token_from_headers(headers) {
        Some(t) => Some(t),
        None => stored(state, user_id, PRINTABLES_TOKEN).await,
    }
}

#[derive(Serialize, ToSchema)]
pub struct IntegrationStatus {
    /// The server keeps a token for you.
    pub configured: bool,
    /// When the token expires (unix seconds), if it says.
    pub expires_at: Option<i64>,
    /// The token's expiry has passed: it won't work until you add a new one.
    pub expired: bool,
    /// The token's last characters, to tell which one is saved. Never the token.
    pub hint: Option<String>,
}

impl IntegrationStatus {
    fn of(token: Option<&str>) -> Self {
        match token {
            None => Self {
                configured: false,
                expires_at: None,
                expired: false,
                hint: None,
            },
            Some(t) => Self {
                configured: true,
                expires_at: bambu::token_expiry(t),
                expired: bambu::token_expiry(t)
                    .is_some_and(|exp| exp <= time::OffsetDateTime::now_utc().unix_timestamp()),
                hint: (t.chars().count() >= 12).then(|| {
                    t.chars()
                        .rev()
                        .take(4)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect()
                }),
            },
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct IntegrationsResponse {
    pub bambu: IntegrationStatus,
    pub thingiverse: IntegrationStatus,
    pub printables: IntegrationStatus,
}

#[derive(Deserialize, ToSchema)]
pub struct SetTokenRequest {
    /// The Thingiverse app token, or the Printables `auth.access_token` cookie value.
    pub token: String,
}

#[utoipa::path(
    get,
    path = "/api/integrations",
    tag = "Integrations",
    responses((status = 200, description = "Which tokens the server keeps for you", body = IntegrationsResponse))
)]
pub async fn list_integrations(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Json<IntegrationsResponse> {
    let (bambu, thingiverse, printables) = (
        stored(&state, &user.id, BAMBU_TOKEN).await,
        stored(&state, &user.id, THINGIVERSE_TOKEN).await,
        stored(&state, &user.id, PRINTABLES_TOKEN).await,
    );
    Json(IntegrationsResponse {
        bambu: IntegrationStatus::of(bambu.as_deref()),
        thingiverse: IntegrationStatus::of(thingiverse.as_deref()),
        printables: IntegrationStatus::of(printables.as_deref()),
    })
}

fn invalid_token() -> ApiErrorResponse {
    ApiErrorResponse::new(
        StatusCode::BAD_REQUEST,
        "invalid_token",
        "That does not look like a token.",
    )
}

fn clean(token: &str) -> Result<String, ApiErrorResponse> {
    let token = token.trim().trim_start_matches("Bearer ").trim();
    if bambu_routes::valid_token(token) {
        Ok(token.to_string())
    } else {
        Err(invalid_token())
    }
}

async fn save(
    state: &AppState,
    user: &CurrentUser,
    name: &str,
    token: &str,
) -> Result<Json<IntegrationStatus>, ApiErrorResponse> {
    db::set_token(state.db.pool(), &user.id, name, token, &now_rfc3339())
        .await
        .map_err(db_error)?;
    Ok(Json(IntegrationStatus::of(Some(token))))
}

#[utoipa::path(
    put,
    path = "/api/integrations/thingiverse/token",
    tag = "Integrations",
    request_body = SetTokenRequest,
    responses(
        (status = 200, description = "Saved", body = IntegrationStatus),
        (status = 400, description = "Malformed token, or Thingiverse rejected it (code thingiverse_token_rejected)", body = ApiErrorBody),
    )
)]
pub async fn set_thingiverse_token(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(body): Json<SetTokenRequest>,
) -> Result<Json<IntegrationStatus>, ApiErrorResponse> {
    let token = clean(&body.token)?;
    match lima_importers::thingiverse::verify_token(&state.http, &token).await {
        Ok(true) => {}
        Ok(false) => {
            return Err(ApiErrorResponse::new(
                StatusCode::BAD_REQUEST,
                "thingiverse_token_rejected",
                "Thingiverse rejected this token.",
            ));
        }
        // Thingiverse can't be asked right now: keep it, the next import will tell.
        Err(e) => tracing::warn!("Could not check the Thingiverse token: {e}"),
    }
    save(&state, &user, THINGIVERSE_TOKEN, &token).await
}

#[utoipa::path(
    put,
    path = "/api/integrations/printables/token",
    tag = "Integrations",
    request_body = SetTokenRequest,
    responses(
        (status = 200, description = "Saved", body = IntegrationStatus),
        (status = 400, description = "Malformed or already expired token", body = ApiErrorBody),
    )
)]
pub async fn set_printables_token(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(body): Json<SetTokenRequest>,
) -> Result<Json<IntegrationStatus>, ApiErrorResponse> {
    let token = clean(&body.token)?;
    if bambu::token_expiry(&token)
        .is_some_and(|exp| exp <= time::OffsetDateTime::now_utc().unix_timestamp())
    {
        return Err(ApiErrorResponse::new(
            StatusCode::BAD_REQUEST,
            "printables_token_expired",
            "That Printables token has expired. Copy a fresh one from printables.com.",
        ));
    }
    save(&state, &user, PRINTABLES_TOKEN, &token).await
}

#[utoipa::path(
    post,
    path = "/api/integrations/bambu/save",
    tag = "Integrations",
    responses(
        (status = 200, description = "This browser's Bambu login is now kept for your imports and syncs", body = IntegrationStatus),
        (status = 400, description = "This browser has no Bambu login (code bambu_login_required)", body = ApiErrorBody),
        (status = 401, description = "Bambu rejected this browser's login (code bambu_login_required)", body = ApiErrorBody),
    )
)]
pub async fn save_bambu_login(
    State(state): State<AppState>,
    user: CurrentUser,
    headers: HeaderMap,
) -> Result<Response, ApiErrorResponse> {
    // Nothing to keep is a bad request, not a lapsed session: a 401 here would sign the UI out.
    let Some(token) = bambu_routes::token_from_headers(&headers) else {
        return Err(ApiErrorResponse::new(
            StatusCode::BAD_REQUEST,
            "bambu_login_required",
            "Log in to your Bambu account first.",
        ));
    };
    match bambu::verify_token(&state.http, &token).await {
        Ok(true) => {}
        Ok(false) => return Ok(bambu_routes::login_required()),
        Err(e) => tracing::warn!("Could not check the Bambu token: {e}"),
    }
    Ok(save(&state, &user, BAMBU_TOKEN, &token)
        .await?
        .into_response())
}

async fn delete(state: &AppState, user: &CurrentUser, name: &str) -> Result<(), ApiErrorResponse> {
    db::delete_token(state.db.pool(), &user.id, name)
        .await
        .map_err(db_error)
}

#[utoipa::path(
    delete,
    path = "/api/integrations/thingiverse/token",
    tag = "Integrations",
    responses((status = 204, description = "Removed"))
)]
pub async fn delete_thingiverse_token(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<StatusCode, ApiErrorResponse> {
    delete(&state, &user, THINGIVERSE_TOKEN).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete,
    path = "/api/integrations/printables/token",
    tag = "Integrations",
    responses((status = 204, description = "Removed"))
)]
pub async fn delete_printables_token(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<StatusCode, ApiErrorResponse> {
    delete(&state, &user, PRINTABLES_TOKEN).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete,
    path = "/api/integrations/bambu/token",
    tag = "Integrations",
    responses((status = 204, description = "Removed, and this browser's Bambu cookie cleared"))
)]
pub async fn delete_bambu_token(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Response, ApiErrorResponse> {
    delete(&state, &user, BAMBU_TOKEN).await?;
    let mut res = StatusCode::NO_CONTENT.into_response();
    res.headers_mut()
        .append(header::SET_COOKIE, bambu_routes::clear_cookie());
    Ok(res)
}
