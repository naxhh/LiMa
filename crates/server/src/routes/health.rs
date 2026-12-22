use axum::{Json, extract::State, http::StatusCode};
use serde::Serialize;
use utoipa::ToSchema;

use crate::state::AppState;

#[derive(Serialize, ToSchema)]
pub struct HealthResponse {
    db: bool,
    /// Server version.
    version: &'static str,
    /// Optional API features this server has, so clients that ship separately (the browser
    /// extension) can tell what they may call. Names are only ever added.
    features: &'static [&'static str],
}

/// See `HealthResponse::features`.
///
/// `auth_required`: every call but `/api/health` and `/api/auth/*` needs a sign-in, so a client
/// without a session sends an API token (`api_tokens`) as `Authorization: Bearer`. A server
/// that lacks `auth_required` has no accounts and needs no credentials.
const FEATURES: &[&str] = &[
    "api_tokens",
    "auth_required",
    "bambu_token_header",
    "import_lookup",
    "printables_token_header",
];

#[utoipa::path(
    get,
    path = "/api/health",
    responses(
        (status = 200, description = "Health check successful", body = HealthResponse),
        (status = 503, description = "Database connection failed")
    )
)]
pub async fn health_check(
    State(state): State<AppState>,
) -> Result<Json<HealthResponse>, StatusCode> {
    match lima_db::queries::ping(state.db.pool()).await {
        Ok(_) => Ok(Json(HealthResponse {
            db: true,
            version: env!("CARGO_PKG_VERSION"),
            features: FEATURES,
        })),
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}
