//! Importing a whole collection from Printables, MakerWorld or Thingiverse, and its sync settings.

use std::collections::HashSet;

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use lima_db::queries::collection_sources::{self as db, SourceRow};
use lima_importers::collections::{CollectionRef, parse_collection_url};
use lima_importers::{ImportError, Source, Tokens};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::auth::CurrentUser;
use crate::collection_sync::{self, BAMBU_TOKEN, CollectionJob, source_name};
use crate::models::http_error::{ApiErrorBody, ApiErrorResponse};
use crate::routes::bambu;
use crate::routes::imports::{fetch_error, now_rfc3339, printables_token_from_headers};
use crate::routes::integrations::{self, TokenSet};
use crate::state::AppState;

#[derive(Deserialize, ToSchema)]
pub struct CollectionPreviewRequest {
    pub url: String,
}

#[derive(Serialize, ToSchema)]
pub struct CollectionPreviewResponse {
    /// `printables`, `makerworld` or `thingiverse`.
    pub source: String,
    pub url: String,
    pub name: String,
    pub description: String,
    pub author: Option<String>,
    pub models: Vec<CollectionPreviewModel>,
    /// The collection has more models than can be imported at once (1,000).
    pub truncated: bool,
    /// Already imported: the LiMa collection it went to (only when the caller can see it).
    pub collection_id: Option<String>,
    /// Downloading files needs a Bambu login (MakerWorld).
    pub login_required: bool,
    pub logged_in: bool,
}

#[derive(Serialize, ToSchema)]
pub struct CollectionPreviewModel {
    pub id: String,
    pub name: String,
    pub url: String,
    pub cover: Option<String>,
    pub author: Option<String>,
    /// The library already has a project from this model page: it's linked, not downloaded.
    pub project_id: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct StartCollectionImportRequest {
    pub url: String,
    /// Models to import, from the preview. The rest are left out (also by later syncs).
    pub model_ids: Vec<String>,
    /// Keep importing models added to the source collection, and delete (to the trash) the
    /// ones removed from it. MakerWorld stores the Bambu login on the server for this.
    #[serde(default)]
    pub keep_in_sync: bool,
    /// LiMa collection name; defaults to the source collection's.
    pub name: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct StartCollectionImportResponse {
    pub job_id: String,
    pub collection_id: String,
}

#[derive(Serialize, ToSchema)]
pub struct CollectionSourceResponse {
    pub source: String,
    pub url: String,
    pub keep_in_sync: bool,
    pub last_synced_at: Option<String>,
    pub last_error: Option<String>,
    /// Models seen in the source collection.
    pub models: usize,
    /// Models left out (unticked, or whose project was deleted).
    pub excluded: usize,
    /// Models that couldn't be imported yet (retried on the next sync).
    pub failed: usize,
    /// The sync running now, if any.
    pub job_id: Option<String>,
    /// MakerWorld: whether the server has a Bambu login for background syncs.
    pub has_login: bool,
    /// How often synced collections are checked, in hours (0 = only by hand).
    pub interval_hours: u64,
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateCollectionSourceRequest {
    pub keep_in_sync: bool,
}

#[derive(Serialize, ToSchema)]
pub struct StartSyncResponse {
    pub job_id: String,
}

fn db_error(e: sqlx::Error) -> ApiErrorResponse {
    ApiErrorResponse::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "db_failure",
        "Database failure",
    )
    .with_cause(&e.to_string())
}

fn parse(url: &str) -> Result<CollectionRef, ApiErrorResponse> {
    parse_collection_url(url).ok_or_else(|| {
        ApiErrorResponse::new(
            StatusCode::BAD_REQUEST,
            "unsupported_url",
            "Only Printables, MakerWorld and Thingiverse collection links can be imported.",
        )
    })
}

async fn fetch(
    state: &AppState,
    user_id: &str,
    c: &CollectionRef,
) -> Result<lima_importers::collections::RemoteCollection, ApiErrorResponse> {
    // Thingiverse needs the user's own app token.
    let thingiverse = integrations::stored(state, user_id, integrations::THINGIVERSE_TOKEN).await;
    let tokens = Tokens {
        thingiverse: thingiverse.as_deref(),
        ..Default::default()
    };
    match lima_importers::collections::fetch_collection(&state.http, c, tokens).await {
        Ok(remote) => Ok(remote),
        Err(e) => {
            if let (ImportError::TokenRejected, Some(t)) = (&e, &thingiverse) {
                integrations::forget_rejected(state, user_id, integrations::THINGIVERSE_TOKEN, t)
                    .await;
            }
            Err(match e {
                ImportError::NotFound => ApiErrorResponse::new(
                    StatusCode::NOT_FOUND,
                    "collection_not_found",
                    "No collection found at that link.",
                ),
                e => fetch_error(e),
            })
        }
    }
}

/// The Bambu token of this request (or the one kept for the user), checked with Bambu. `Err`
/// asks the UI for a login.
// reason: axum's Response error type is fixed; boxing it would change every call site.
#[allow(clippy::result_large_err)]
async fn bambu_token(
    state: &AppState,
    user_id: &str,
    headers: &HeaderMap,
) -> Result<String, Response> {
    let token = bambu::request_token(state, user_id, headers)
        .await
        .ok_or_else(bambu::login_required)?;
    match lima_importers::bambu::verify_token(&state.http, &token).await {
        Ok(false) => {
            bambu::forget_rejected(state, user_id, &token).await;
            Err(bambu::login_required())
        }
        Ok(true) => Ok(token),
        Err(e) => {
            tracing::warn!("Could not check the Bambu token: {e}");
            Ok(token)
        }
    }
}

#[utoipa::path(
    post,
    path = "/api/imports/collections/preview",
    tag = "Imports",
    request_body = CollectionPreviewRequest,
    responses(
        (status = 200, description = "The collection and its models", body = CollectionPreviewResponse),
        (status = 400, description = "Not a Printables, MakerWorld or Thingiverse collection link", body = ApiErrorBody),
        (status = 404, description = "Collection not found", body = ApiErrorBody),
        (status = 412, description = "Thingiverse token missing or rejected", body = ApiErrorBody),
    )
)]
pub async fn collection_preview(
    State(state): State<AppState>,
    user: CurrentUser,
    headers: HeaderMap,
    Json(body): Json<CollectionPreviewRequest>,
) -> Result<Json<CollectionPreviewResponse>, ApiErrorResponse> {
    let c = parse(&body.url)?;
    let remote = fetch(&state, &user.id, &c).await?;
    let pool = state.db.pool();
    let mut models = Vec::with_capacity(remote.models.len());
    for m in remote.models {
        let project_id = db::project_for_url(pool, &m.url).await.map_err(db_error)?;
        models.push(CollectionPreviewModel {
            id: m.id,
            name: m.name,
            url: m.url,
            cover: m.cover,
            author: m.author,
            project_id,
        });
    }
    let linked = db::by_source(pool, source_name(remote.source), &remote.source_id)
        .await
        .map_err(db_error)?;
    let linked = visible_collection(pool, &user, linked).await?;
    Ok(Json(CollectionPreviewResponse {
        source: source_name(remote.source).into(),
        url: remote.url,
        name: remote.name,
        description: remote.description,
        author: remote.author,
        models,
        truncated: remote.truncated,
        collection_id: linked.map(|l| l.collection_id),
        login_required: remote.source.downloads_need_login() || remote.source == Source::Printables,
        logged_in: match remote.source {
            Source::Printables => {
                integrations::request_printables_token(&state, &user.id, &headers)
                    .await
                    .is_some()
            }
            _ => bambu::request_token(&state, &user.id, &headers)
                .await
                .is_some(),
        },
    }))
}

/// Creates the imported collection for `owner_id`, shared, under the first free name: "Toys", "Toys (2)", ...
pub(crate) async fn free_collection(
    pool: &sqlx::Pool<sqlx::Sqlite>,
    owner_id: &str,
    base: &str,
    description: &str,
    now: &str,
) -> Result<lima_db::queries::collections::CollectionRow, ApiErrorResponse> {
    use lima_db::queries::collections::{SHARED, create_collection, find_collection_id_by_name};
    for n in 1..=50 {
        let name = if n == 1 {
            base.to_string()
        } else {
            format!("{base} ({n})")
        };
        if find_collection_id_by_name(pool, owner_id, &name)
            .await
            .map_err(db_error)?
            .is_some()
        {
            continue;
        }
        return create_collection(pool, owner_id, &name, description, SHARED, now)
            .await
            .map_err(db_error);
    }
    Err(ApiErrorResponse::new(
        StatusCode::CONFLICT,
        "collection_name_taken",
        "No free collection name",
    ))
}

#[utoipa::path(
    post,
    path = "/api/imports/collections",
    tag = "Imports",
    request_body = StartCollectionImportRequest,
    responses(
        (status = 202, description = "LiMa collection created; models are importing", body = StartCollectionImportResponse),
        (status = 401, description = "Bambu login required (code bambu_login_required)", body = ApiErrorBody),
        (status = 409, description = "Already imported (code collection_already_imported)", body = ApiErrorBody),
    )
)]
pub async fn start_collection_import(
    State(state): State<AppState>,
    user: CurrentUser,
    headers: HeaderMap,
    Json(body): Json<StartCollectionImportRequest>,
) -> Response {
    match start_inner(state, user, headers, body).await {
        Ok(r) => (StatusCode::ACCEPTED, Json(r)).into_response(),
        Err(r) => r,
    }
}

// reason: axum's Response error type is fixed; boxing it would change every call site.
#[allow(clippy::result_large_err)]
async fn start_inner(
    state: AppState,
    user: CurrentUser,
    headers: HeaderMap,
    body: StartCollectionImportRequest,
) -> Result<StartCollectionImportResponse, Response> {
    let c = parse(&body.url).map_err(IntoResponse::into_response)?;
    let remote = fetch(&state, &user.id, &c)
        .await
        .map_err(IntoResponse::into_response)?;
    let pool = state.db.pool();
    let source = source_name(remote.source);
    if let Some(existing) = db::by_source(pool, source, &remote.source_id)
        .await
        .map_err(|e| db_error(e).into_response())?
    {
        let error = ApiErrorResponse::new(
            StatusCode::CONFLICT,
            "collection_already_imported",
            "That collection was already imported.",
        );
        return Err(
            match visible_collection(pool, &user, Some(existing))
                .await
                .map_err(IntoResponse::into_response)?
            {
                Some(visible) => error.with_cause(&visible.collection_id).into_response(),
                None => error.into_response(),
            },
        );
    }

    let selected: HashSet<String> = body.model_ids.into_iter().collect();
    let token = if remote.source == Source::Makerworld && !selected.is_empty() {
        Some(bambu_token(&state, &user.id, &headers).await?)
    } else {
        None
    };
    let printables_token = if remote.source == Source::Printables {
        integrations::request_printables_token(&state, &user.id, &headers).await
    } else {
        None
    };
    let now = now_rfc3339();
    if body.keep_in_sync {
        for (name, t) in [
            (BAMBU_TOKEN, &token),
            (integrations::PRINTABLES_TOKEN, &printables_token),
        ] {
            if let Some(t) = t {
                db::set_token(pool, &user.id, name, t, &now)
                    .await
                    .map_err(|e| db_error(e).into_response())?;
            }
        }
    }

    let base = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(&remote.name)
        .to_string();
    let base = if base.is_empty() {
        format!("{source} collection {}", remote.source_id)
    } else {
        base
    };
    let collection = free_collection(pool, &user.id, &base, &remote.description, &now)
        .await
        .map_err(IntoResponse::into_response)?;

    let row = SourceRow {
        id: uuid::Uuid::new_v4().to_string(),
        collection_id: collection.id.clone(),
        source: source.into(),
        source_id: remote.source_id.clone(),
        url: remote.url.clone(),
        keep_in_sync: body.keep_in_sync,
        last_synced_at: None,
        last_error: None,
        created_at: now,
    };
    db::create(pool, &row)
        .await
        .map_err(|e| db_error(e).into_response())?;
    let job_id = collection_sync::start(
        &state,
        row,
        Some(selected),
        TokenSet {
            bambu: token,
            printables: printables_token,
            ..Default::default()
        },
        "import",
        Some(&user.id),
    )
    .await;
    Ok(StartCollectionImportResponse {
        job_id,
        collection_id: collection.id,
    })
}

#[utoipa::path(
    get,
    path = "/api/imports/collections/{job_id}",
    tag = "Imports",
    params(("job_id" = String, Path)),
    responses(
        (status = 200, description = "Progress of a collection import or sync", body = CollectionJob),
        (status = 404, description = "Unknown job, finished more than an hour ago, or started by another user (admins see every job)", body = ApiErrorBody),
    )
)]
pub async fn collection_job_status(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(job_id): Path<String>,
) -> Result<Json<CollectionJob>, ApiErrorResponse> {
    collection_sync::job_for(&state, &job_id, &user)
        .map(Json)
        .ok_or_else(|| {
            ApiErrorResponse::new(StatusCode::NOT_FOUND, "job_not_found", "Unknown import job")
        })
}

/// The source, when the collection it fills is one the user can see.
async fn visible_collection(
    pool: &sqlx::Pool<sqlx::Sqlite>,
    user: &CurrentUser,
    source: Option<SourceRow>,
) -> Result<Option<SourceRow>, ApiErrorResponse> {
    let Some(source) = source else {
        return Ok(None);
    };
    let collection = lima_db::queries::collections::get_collection(pool, &source.collection_id)
        .await
        .map_err(db_error)?;
    Ok(collection
        .filter(|c| c.visible_to(&user.viewer()))
        .map(|_| source))
}

/// The source of a collection the user can change (its owner, or an admin): 404 for one they
/// can't see, 403 for one they can only look at.
async fn source_of(
    state: &AppState,
    user: &CurrentUser,
    collection_id: &str,
) -> Result<SourceRow, ApiErrorResponse> {
    crate::routes::collections::editable(state.db.pool(), &user.viewer(), collection_id).await?;
    db::by_collection(state.db.pool(), collection_id)
        .await
        .map_err(db_error)?
        .ok_or_else(|| {
            ApiErrorResponse::new(
                StatusCode::NOT_FOUND,
                "no_source",
                "This collection wasn't imported from a site",
            )
        })
}

/// Whether the user owns the collection the source fills (an admin acting on someone else's
/// collection does not).
// reason: axum's Response error type is fixed; boxing it would change every call site.
#[allow(clippy::result_large_err)]
async fn is_owner(state: &AppState, user: &CurrentUser, s: &SourceRow) -> Result<bool, Response> {
    Ok(db::collection_owner(state.db.pool(), &s.collection_id)
        .await
        .map_err(|e| db_error(e).into_response())?
        .is_some_and(|(owner, _)| owner == user.id))
}

async fn source_response(
    state: &AppState,
    user: &CurrentUser,
    s: SourceRow,
) -> Result<CollectionSourceResponse, ApiErrorResponse> {
    let items = db::items(state.db.pool(), &s.id).await.map_err(db_error)?;
    // Background syncs download with the collection owner's login.
    let has_login = s.source != "makerworld"
        || match db::collection_owner(state.db.pool(), &s.collection_id)
            .await
            .map_err(db_error)?
        {
            Some((owner, _)) => bambu::stored_token(state, &owner).await.is_some(),
            None => false,
        };
    Ok(CollectionSourceResponse {
        // Only a job the user may follow; someone else's sync of it is not shown.
        job_id: collection_sync::running_job(state, &s.collection_id)
            .filter(|id| collection_sync::job_for(state, id, user).is_some()),
        models: items.len(),
        excluded: items.iter().filter(|i| i.excluded).count(),
        failed: items
            .iter()
            .filter(|i| !i.excluded && i.project_id.is_none() && i.last_error.is_some())
            .count(),
        source: s.source,
        url: s.url,
        keep_in_sync: s.keep_in_sync,
        last_synced_at: s.last_synced_at,
        last_error: s.last_error,
        has_login,
        interval_hours: state.collection_sync_hours,
    })
}

#[utoipa::path(
    get,
    path = "/api/collections/{collection_id}/source",
    tag = "Collections",
    params(("collection_id" = String, Path)),
    responses(
        (status = 200, description = "Where the collection was imported from, and its sync state", body = CollectionSourceResponse),
        (status = 403, description = "Only the collection's owner or an admin can use its source", body = ApiErrorBody),
        (status = 404, description = "Collection not found, or not imported from a site", body = ApiErrorBody),
    )
)]
pub async fn get_collection_source(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(collection_id): Path<String>,
) -> Result<Json<CollectionSourceResponse>, ApiErrorResponse> {
    let s = source_of(&state, &user, &collection_id).await?;
    Ok(Json(source_response(&state, &user, s).await?))
}

#[utoipa::path(
    patch,
    path = "/api/collections/{collection_id}/source",
    tag = "Collections",
    params(("collection_id" = String, Path)),
    request_body = UpdateCollectionSourceRequest,
    responses(
        (status = 200, description = "Updated", body = CollectionSourceResponse),
        (status = 401, description = "Turning on sync for MakerWorld needs a Bambu login", body = ApiErrorBody),
        (status = 403, description = "Only the collection's owner or an admin can use its source", body = ApiErrorBody),
        (status = 404, description = "Collection not found, or not imported from a site", body = ApiErrorBody),
    )
)]
// reason: axum's Response error type is fixed; boxing it would change every call site.
#[allow(clippy::result_large_err)]
pub async fn update_collection_source(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(collection_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<UpdateCollectionSourceRequest>,
) -> Result<Json<CollectionSourceResponse>, Response> {
    let s = source_of(&state, &user, &collection_id)
        .await
        .map_err(IntoResponse::into_response)?;
    // Syncs use the owner's login: it is the owner who saves it here. An admin turning sync
    // on for someone else's collection leaves the owner's login (or lack of one) as it is.
    if body.keep_in_sync && s.source == "makerworld" && is_owner(&state, &user, &s).await? {
        let token = bambu_token(&state, &user.id, &headers).await?;
        db::set_token(
            state.db.pool(),
            &user.id,
            BAMBU_TOKEN,
            &token,
            &now_rfc3339(),
        )
        .await
        .map_err(|e| db_error(e).into_response())?;
    }
    // Printables needs none to turn sync on, but the owner's, when they have one in hand, is kept
    // so scheduled syncs can download.
    if body.keep_in_sync
        && s.source == "printables"
        && let Some(t) = printables_token_from_headers(&headers)
        && is_owner(&state, &user, &s).await?
    {
        db::set_token(
            state.db.pool(),
            &user.id,
            integrations::PRINTABLES_TOKEN,
            &t,
            &now_rfc3339(),
        )
        .await
        .map_err(|e| db_error(e).into_response())?;
    }
    db::set_keep_in_sync(state.db.pool(), &s.id, body.keep_in_sync)
        .await
        .map_err(|e| db_error(e).into_response())?;
    let s = source_of(&state, &user, &collection_id)
        .await
        .map_err(IntoResponse::into_response)?;
    Ok(Json(
        source_response(&state, &user, s)
            .await
            .map_err(IntoResponse::into_response)?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/collections/{collection_id}/source/sync",
    tag = "Collections",
    params(("collection_id" = String, Path)),
    responses(
        (status = 202, description = "Sync started (or already running)", body = StartSyncResponse),
        (status = 403, description = "Only the collection's owner or an admin can use its source", body = ApiErrorBody),
        (status = 404, description = "Collection not found, or not imported from a site", body = ApiErrorBody),
        (status = 409, description = "Another user's sync of this collection is running (code sync_running)", body = ApiErrorBody),
    )
)]
pub async fn sync_collection_now(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(collection_id): Path<String>,
    headers: HeaderMap,
) -> Result<(StatusCode, Json<StartSyncResponse>), ApiErrorResponse> {
    let s = source_of(&state, &user, &collection_id).await?;
    // Someone else's run of this collection is already going: don't hand out its job.
    if let Some(running) = collection_sync::running_job(&state, &collection_id)
        && collection_sync::job_for(&state, &running, &user).is_none()
    {
        return Err(ApiErrorResponse::new(
            StatusCode::CONFLICT,
            "sync_running",
            "Another user is already syncing this collection",
        ));
    }
    // The owner's logins: this browser's first when the owner is syncing (refreshing the stored
    // ones with it), else the stored ones. Nobody else's login is used for someone's collection.
    let mut tokens = TokenSet::default();
    if s.source == "makerworld" || s.source == "printables" {
        let (owner, _) = db::collection_owner(state.db.pool(), &s.collection_id)
            .await
            .map_err(db_error)?
            .ok_or_else(|| {
                ApiErrorResponse::new(StatusCode::NOT_FOUND, "no_source", "Collection not found")
            })?;
        let (name, from_browser) = if s.source == "makerworld" {
            (BAMBU_TOKEN, bambu::token_from_headers(&headers))
        } else {
            (
                integrations::PRINTABLES_TOKEN,
                printables_token_from_headers(&headers),
            )
        };
        let token = match from_browser.filter(|_| owner == user.id) {
            Some(t) => {
                if s.keep_in_sync {
                    db::set_token(state.db.pool(), &owner, name, &t, &now_rfc3339())
                        .await
                        .map_err(db_error)?;
                }
                Some(t)
            }
            None => integrations::stored(&state, &owner, name).await,
        };
        if s.source == "makerworld" {
            tokens.bambu = token;
        } else {
            tokens.printables = token;
        }
    }
    let job_id = collection_sync::start(&state, s, None, tokens, "manual", Some(&user.id)).await;
    Ok((StatusCode::ACCEPTED, Json(StartSyncResponse { job_id })))
}
