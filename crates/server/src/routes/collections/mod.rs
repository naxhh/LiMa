//! Collections: hand-picked groups of projects.

pub mod create;
pub mod delete;
pub mod detail;
pub mod list;
pub mod membership;
pub mod update;

use axum::http::StatusCode;
use lima_db::queries::collections::{CollectionRow, CoverImage, Viewer};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::models::http_error::ApiErrorResponse;

/// Most cover images returned per collection.
pub(crate) const COVERS_PER_COLLECTION: i64 = 4;

#[derive(Serialize, ToSchema)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub description: String,
    /// The built-in Favourites collection: always exists, can't be renamed or deleted.
    pub is_favourites: bool,
    pub owner_id: String,
    /// Username of the owner.
    pub owner: String,
    /// `shared`: everyone can see it. `private`: only the owner (and admins) can. Favourites are always private.
    pub visibility: Visibility,
    /// The caller can rename, delete and change the projects of this collection: the owner and admins.
    pub can_edit: bool,
    pub project_count: i64,
    /// Main images of up to 4 of the most recently added projects, for previews.
    pub covers: Vec<CollectionCover>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Serialize, ToSchema)]
pub struct CollectionCover {
    pub project_id: String,
    pub asset_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    Shared,
    Private,
}

impl Visibility {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shared => lima_db::queries::collections::SHARED,
            Self::Private => lima_db::queries::collections::PRIVATE,
        }
    }
}

impl Collection {
    pub(crate) fn from_row(row: CollectionRow, covers: Vec<CoverImage>, viewer: &Viewer) -> Self {
        Self {
            can_edit: row.editable_by(viewer),
            visibility: if row.visibility == lima_db::queries::collections::PRIVATE {
                Visibility::Private
            } else {
                Visibility::Shared
            },
            id: row.id,
            name: row.name,
            description: row.description,
            is_favourites: row.system_key.as_deref()
                == Some(lima_db::queries::collections::FAVOURITES_KEY),
            owner_id: row.owner_id,
            owner: row.owner,
            project_count: row.project_count,
            covers: covers
                .into_iter()
                .map(|c| CollectionCover {
                    project_id: c.project_id,
                    asset_id: c.asset_id,
                })
                .collect(),
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

pub(crate) fn now() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap()
}

pub(crate) fn db_error(e: impl ToString) -> ApiErrorResponse {
    ApiErrorResponse::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "db_failure",
        "Database failure",
    )
    .with_cause(&e.to_string())
}

pub(crate) fn not_found() -> ApiErrorResponse {
    ApiErrorResponse::new(
        StatusCode::NOT_FOUND,
        "collection_not_found",
        "Collection not found",
    )
}

pub(crate) fn invalid_name() -> ApiErrorResponse {
    ApiErrorResponse::new(
        StatusCode::BAD_REQUEST,
        "invalid_collection_name",
        "Collection name must be 1 to 100 characters",
    )
}

pub(crate) fn invalid_description() -> ApiErrorResponse {
    ApiErrorResponse::new(
        StatusCode::BAD_REQUEST,
        "invalid_collection_description",
        "Collection description must be at most 2000 characters",
    )
}

pub(crate) fn protected() -> ApiErrorResponse {
    ApiErrorResponse::new(
        StatusCode::CONFLICT,
        "collection_protected",
        "Favourites is a built-in collection and can't be renamed or deleted",
    )
}

pub(crate) fn name_taken(existing_id: &str) -> ApiErrorResponse {
    ApiErrorResponse::new(
        StatusCode::CONFLICT,
        "collection_name_taken",
        "A collection with that name already exists",
    )
    .with_details(serde_json::json!({ "collection_id": existing_id }))
}

pub(crate) fn forbidden() -> ApiErrorResponse {
    ApiErrorResponse::new(
        StatusCode::FORBIDDEN,
        "collection_forbidden",
        "Only the owner or an admin can change this collection",
    )
}

/// A collection the viewer can see, or 404: one they can't see doesn't exist for them.
pub(crate) async fn visible(
    pool: &sqlx::Pool<sqlx::Sqlite>,
    viewer: &Viewer,
    id: &str,
) -> Result<CollectionRow, ApiErrorResponse> {
    lima_db::queries::collections::get_collection(pool, id)
        .await
        .map_err(db_error)?
        .filter(|row| row.visible_to(viewer))
        .ok_or_else(not_found)
}

/// A collection the viewer can change: 404 when they can't see it, 403 when they can only look.
pub(crate) async fn editable(
    pool: &sqlx::Pool<sqlx::Sqlite>,
    viewer: &Viewer,
    id: &str,
) -> Result<CollectionRow, ApiErrorResponse> {
    let row = visible(pool, viewer, id).await?;
    if row.editable_by(viewer) {
        Ok(row)
    } else {
        Err(forbidden())
    }
}

/// Loads one collection with its covers, or 404.
pub(crate) async fn load(
    pool: &sqlx::Pool<sqlx::Sqlite>,
    viewer: &Viewer,
    id: &str,
) -> Result<Collection, ApiErrorResponse> {
    let row = visible(pool, viewer, id).await?;
    let mut covers = lima_db::queries::collections::cover_images(
        pool,
        std::slice::from_ref(&row.id),
        COVERS_PER_COLLECTION,
    )
    .await
    .map_err(db_error)?;
    let c = covers.remove(&row.id).unwrap_or_default();
    Ok(Collection::from_row(row, c, viewer))
}
