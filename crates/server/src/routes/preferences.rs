//! `/api/preferences`: the caller's own interface choices. They are read with the signed-in
//! user (`GET /api/auth/me` and the login response), so the UI has them before it renders.

use axum::{Json, extract::State, http::StatusCode};
use lima_db::queries::preferences;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::auth::db_error;
use crate::auth::CurrentUser;
use crate::models::http_error::{ApiErrorBody, ApiErrorResponse};
use crate::state::AppState;

const SORT_MAX: usize = 32;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Light,
    Dark,
}

/// A field that is missing was never chosen: the client uses its own default.
#[derive(Debug, Default, Serialize, Deserialize, ToSchema)]
pub struct Preferences {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
    /// The library's sort, as the UI names it (for example `size-desc`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub library_sort: Option<String>,
    /// The sort of collection pages, as the UI names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection_sort: Option<String>,
}

fn parse(data: &str) -> Preferences {
    serde_json::from_str(data).unwrap_or_else(|e| {
        tracing::warn!("Ignoring unreadable user preferences: {e}");
        Preferences::default()
    })
}

pub async fn load(state: &AppState, user_id: &str) -> Result<Preferences, ApiErrorResponse> {
    let data = preferences::get(state.db.pool(), user_id)
        .await
        .map_err(db_error)?;
    Ok(data.as_deref().map(parse).unwrap_or_default())
}

/// Sort names belong to the UI, so only their shape is checked.
fn valid_sort(sort: &str) -> bool {
    (1..=SORT_MAX).contains(&sort.len()) && sort.chars().all(|c| c.is_ascii_lowercase() || c == '-')
}

#[utoipa::path(
    patch,
    path = "/api/preferences",
    tag = "Auth",
    request_body = Preferences,
    responses(
        (status = 200, description = "Saved: all your preferences. Fields left out of the request keep their value.", body = Preferences),
        (status = 400, description = "A sort that isn't 1 to 32 lowercase letters and dashes (code invalid_sort)", body = ApiErrorBody),
    )
)]
pub async fn update_preferences(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(changes): Json<Preferences>,
) -> Result<Json<Preferences>, ApiErrorResponse> {
    let mut sorts = [&changes.library_sort, &changes.collection_sort]
        .into_iter()
        .flatten();
    if !sorts.all(|s| valid_sort(s)) {
        return Err(ApiErrorResponse::new(
            StatusCode::BAD_REQUEST,
            "invalid_sort",
            "A sort is 1 to 32 lowercase letters and dashes",
        ));
    }
    let changes = serde_json::to_string(&changes).expect("preferences serialize to JSON");
    let data = preferences::merge(state.db.pool(), &user.id, &changes)
        .await
        .map_err(db_error)?;
    Ok(Json(parse(&data)))
}
