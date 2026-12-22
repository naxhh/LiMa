use axum::{
    extract::State,
    http::StatusCode,
    Json,
};
use utoipa::ToSchema;
use serde::Serialize;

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
const FEATURES: &[&str] = &["bambu_token_header", "import_lookup", "printables_token_header"];

#[utoipa::path(
    get,
    path = "/api/health",
    responses(
        (status = 200, description = "Health check successful", body = HealthResponse),
        (status = 503, description = "Database connection failed")
    )
)]
pub async fn health_check(
    State(state): State<AppState>
) -> Result<Json<HealthResponse>, StatusCode> {
    match lima_db::queries::ping(state.db.pool()).await {
        Ok(_) => Ok(Json(HealthResponse { db: true, version: env!("CARGO_PKG_VERSION"), features: FEATURES })),
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}