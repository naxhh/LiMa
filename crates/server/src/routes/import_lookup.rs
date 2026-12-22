//! Is this link already in the library? Lets a client (the browser extension) mark pages
//! and offer "update" instead of a second copy, without fetching anything from the site.

use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::auth::CurrentUser;
use crate::collection_sync::source_name;
use crate::models::http_error::{ApiErrorBody, ApiErrorResponse};
use crate::state::AppState;

/// Most links one call accepts.
const MAX_URLS: usize = 200;

#[derive(Deserialize, ToSchema)]
pub struct LookupRequest {
    pub urls: Vec<String>,
}

#[derive(Serialize, ToSchema)]
pub struct LookupResponse {
    /// One entry per requested URL, in the same order.
    pub items: Vec<LookupItem>,
}

#[derive(Serialize, ToSchema)]
pub struct LookupItem {
    pub url: String,
    /// `model`, `collection` or `unsupported`.
    pub kind: String,
    /// `printables`, `makerworld` or `thingiverse`.
    pub source: Option<String>,
    pub source_id: Option<String>,
    /// The library's project for this model, when it has one.
    pub project: Option<LookupProject>,
    /// The library's collection imported from this collection link, when it has one.
    pub collection: Option<LookupCollection>,
}

#[derive(Serialize, ToSchema)]
pub struct LookupProject {
    pub id: String,
    pub name: String,
    /// Asset whose thumbnail shows it (the cover, or a model when it has no image).
    pub cover_asset_id: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct LookupCollection {
    pub id: String,
    pub name: String,
}

fn db_error(e: sqlx::Error) -> ApiErrorResponse {
    ApiErrorResponse::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "db_failure",
        "Database failure",
    )
    .with_cause(&e.to_string())
}

#[utoipa::path(
    post,
    path = "/api/imports/lookup",
    request_body = LookupRequest,
    responses(
        (status = 200, description = "Which of the links the library already has", body = LookupResponse),
        (status = 400, description = "Too many links", body = ApiErrorBody),
    )
)]
pub async fn import_lookup(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(body): Json<LookupRequest>,
) -> Result<Json<LookupResponse>, ApiErrorResponse> {
    if body.urls.len() > MAX_URLS {
        return Err(ApiErrorResponse::new(
            StatusCode::BAD_REQUEST,
            "too_many_urls",
            "Look up at most 200 links at a time.",
        ));
    }
    let pool = state.db.pool();
    let mut items = Vec::with_capacity(body.urls.len());
    for url in body.urls {
        let mut item = LookupItem {
            url: url.clone(),
            kind: "unsupported".into(),
            source: None,
            source_id: None,
            project: None,
            collection: None,
        };
        if let Some(model) = lima_importers::parse_url(&url) {
            item.kind = "model".into();
            item.source = Some(source_name(model.source).into());
            item.source_id = Some(model.id.clone());
            if let Some(project_id) = lima_db::queries::projects_source::project_for_url_patterns(
                pool,
                &model.url_like_patterns(),
            )
            .await
            .map_err(db_error)?
                && let Some(p) = lima_db::queries::duplicates::describe(pool, &project_id)
                    .await
                    .map_err(db_error)?
            {
                item.project = Some(LookupProject {
                    id: p.project_id,
                    name: p.name,
                    cover_asset_id: p.cover_asset_id,
                });
            }
        } else if let Some(c) = lima_importers::collections::parse_collection_url(&url) {
            item.kind = "collection".into();
            item.source = Some(source_name(c.source).into());
            if let Some(linked) =
                lima_db::queries::collection_sources::by_source(pool, source_name(c.source), &c.id)
                    .await
                    .map_err(db_error)?
                && let Some(col) =
                    lima_db::queries::collections::get_collection(pool, &linked.collection_id)
                        .await
                        .map_err(db_error)?
                && col.visible_to(&user.viewer())
            {
                item.collection = Some(LookupCollection {
                    id: col.id,
                    name: col.name,
                });
            }
            item.source_id = Some(c.id);
        }
        items.push(item);
    }
    Ok(Json(LookupResponse { items }))
}
