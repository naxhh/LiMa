//! Collections imported from Printables, MakerWorld or Thingiverse, and keeping them in sync.
//!
//! A run reads the source collection and brings the LiMa collection in line with it:
//! - new models are imported as projects (or linked, when the library already has a project
//!   from that model page) and added to the collection;
//! - models that left the source are deleted (to the trash) when this collection imported
//!   them, or only taken out of the collection when the project was already in the library;
//! - models the user left unticked, or whose project they deleted, are never imported again.
//!
//! A synced collection is checked `LIMA_COLLECTION_SYNC_HOURS` after its last check
//! (default 12, 0 = only by hand).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lima_db::queries::collection_sources::{self as db, ItemRow, SourceRow};
use lima_importers::collections::{CollectionRef, RemoteCollection};
use lima_importers::{ImportError, ModelRef, Source, Tokens};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::auth::CurrentUser;
use crate::models::http_error::DISK_FULL_MESSAGE;
use crate::routes::imports::{ModelImportError, import_model_now, now_rfc3339};
use crate::routes::integrations::{self, TokenSet};
use crate::state::AppState;

pub const DEFAULT_HOURS: u64 = 12;
/// `integration_tokens` name of a user's Bambu token, used by their synced MakerWorld collections.
pub const BAMBU_TOKEN: &str = "bambu";
const KEEP_FINISHED_SECS: i64 = 3600;

pub fn hours_from_env() -> u64 {
    std::env::var("LIMA_COLLECTION_SYNC_HOURS")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(DEFAULT_HOURS)
}

pub type CollectionJobs = Arc<Mutex<HashMap<String, CollectionJob>>>;

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CollectionJob {
    pub id: String,
    pub collection_id: String,
    /// `running`, `complete` or `failed`.
    pub status: String,
    /// Models to import or link in this run.
    pub total: usize,
    pub done: usize,
    pub imported: usize,
    /// Already in the library: added to the collection without downloading.
    pub linked: usize,
    /// Models that left the source collection.
    pub removed: usize,
    pub failed: Vec<FailedModel>,
    /// Model being imported.
    pub current: Option<String>,
    /// Why the whole run stopped (e.g. the Bambu login expired).
    pub error: Option<String>,
    pub error_code: Option<String>,
    /// The user who started it, or the collection's owner for a scheduled sync: only they and admins can see it.
    #[serde(skip)]
    pub owner_id: Option<String>,
    /// The first import ended with nothing in the collection, so the collection was deleted.
    pub collection_removed: bool,
    #[serde(skip)]
    pub finished_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize, ToSchema)]
pub struct FailedModel {
    pub name: String,
    pub error: String,
}

pub fn source_name(source: Source) -> &'static str {
    match source {
        Source::Printables => "printables",
        Source::Makerworld => "makerworld",
        Source::Thingiverse => "thingiverse",
    }
}

fn parse_source(name: &str) -> Option<Source> {
    match name {
        "makerworld" => Some(Source::Makerworld),
        "thingiverse" => Some(Source::Thingiverse),
        "printables" => Some(Source::Printables),
        _ => None,
    }
}

/// The running job for a collection, if any.
pub fn running_job(state: &AppState, collection_id: &str) -> Option<String> {
    state
        .collection_jobs
        .lock()
        .unwrap()
        .values()
        .find(|j| j.collection_id == collection_id && j.status == "running")
        .map(|j| j.id.clone())
}

pub fn job(state: &AppState, id: &str) -> Option<CollectionJob> {
    state.collection_jobs.lock().unwrap().get(id).cloned()
}

/// The job, if `user` may see it (they started it, or they are an admin).
pub fn job_for(state: &AppState, id: &str, user: &CurrentUser) -> Option<CollectionJob> {
    job(state, id).filter(|j| user.owns_job(j.owner_id.as_deref()))
}

fn update(state: &AppState, job_id: &str, f: impl FnOnce(&mut CollectionJob)) {
    if let Some(job) = state.collection_jobs.lock().unwrap().get_mut(job_id) {
        f(job);
    }
}

/// Starts a run in the background (or returns the one already running). `selected` limits a
/// first import to those model ids; the others are remembered as excluded. `reason` is
/// `import`, `manual` or `scheduled`, as shown in the run history. `owner` is the user who
/// started it (a scheduled run has none: it belongs to the collection's owner); only they and
/// admins can follow the job.
pub async fn start(
    state: &AppState,
    source: SourceRow,
    selected: Option<HashSet<String>>,
    tokens: TokenSet,
    reason: &str,
    owner: Option<&str>,
) -> String {
    if let Some(id) = running_job(state, &source.collection_id) {
        return id;
    }
    let id = uuid::Uuid::new_v4().to_string();
    let (name, collection_owner): (String, Option<String>) =
        sqlx::query_as("SELECT name, owner_id FROM collections WHERE id = ?1")
            .bind(&source.collection_id)
            .fetch_optional(state.db.pool())
            .await
            .ok()
            .flatten()
            .map(|(name, owner)| (name, Some(owner)))
            .unwrap_or_default();
    let owner_id = owner.map(str::to_string).or(collection_owner.clone());
    // The collection's owner's tokens: Thingiverse has no per-request token, and a token a site
    // refuses is dropped from the owner's account.
    let mut tokens = tokens;
    tokens.owner = collection_owner.clone();
    if source.source == "thingiverse"
        && let Some(o) = &collection_owner
    {
        tokens.thingiverse = integrations::stored(state, o, integrations::THINGIVERSE_TOKEN).await;
    }
    if let Err(e) = db::create_run(
        state.db.pool(),
        &id,
        &source.collection_id,
        &name,
        &source.source,
        reason,
        &now_rfc3339(),
    )
    .await
    {
        tracing::warn!("Could not record the collection sync run: {e}");
    }
    let mut jobs = state.collection_jobs.lock().unwrap();
    if let Some(j) = jobs
        .values()
        .find(|j| j.collection_id == source.collection_id && j.status == "running")
    {
        return j.id.clone();
    }
    let cutoff = OffsetDateTime::now_utc().unix_timestamp() - KEEP_FINISHED_SECS;
    jobs.retain(|_, j| j.finished_at.is_none_or(|t| t > cutoff));
    jobs.insert(
        id.clone(),
        CollectionJob {
            id: id.clone(),
            collection_id: source.collection_id.clone(),
            status: "running".into(),
            total: 0,
            done: 0,
            imported: 0,
            linked: 0,
            removed: 0,
            failed: vec![],
            current: None,
            error: None,
            error_code: None,
            owner_id: owner_id.clone(),
            collection_removed: false,
            finished_at: None,
        },
    );
    drop(jobs);
    let (state, job_id, reason) = (state.clone(), id.clone(), reason.to_string());
    tokio::spawn(async move {
        let result = run(
            &state,
            &source,
            &job_id,
            selected,
            tokens,
            owner_id.as_deref(),
        )
        .await;
        let now = now_rfc3339();
        let error = result.as_ref().err().map(|e| e.message.clone());
        if let Err(e) = db::set_result(state.db.pool(), &source.id, &now, error.as_deref()).await {
            tracing::warn!(
                "Could not record the sync result of collection {}: {e}",
                source.collection_id
            );
        }
        // A new collection whose import left it empty is not worth keeping.
        let removed = reason == "import" && delete_if_empty(&state, &source.collection_id).await;
        update(&state, &job_id, |j| {
            j.collection_removed = removed;
            j.current = None;
            j.finished_at = Some(OffsetDateTime::now_utc().unix_timestamp());
            match result {
                Ok(()) => j.status = "complete".into(),
                Err(e) => {
                    j.status = "failed".into();
                    j.error = Some(e.message);
                    j.error_code = Some(e.code.into());
                }
            }
        });
        if let Some(j) = job(&state, &job_id) {
            let failures = serde_json::to_string(&j.failed).unwrap_or_else(|_| "[]".into());
            if let Err(e) = db::finish_run(
                state.db.pool(),
                &job_id,
                &j.status,
                j.imported as i64,
                j.linked as i64,
                j.removed as i64,
                &failures,
                j.error.as_deref(),
                &now,
            )
            .await
            {
                tracing::warn!("Could not record the end of collection sync run {job_id}: {e}");
            }
        }
    });
    id
}

/// Deletes the collection (and its site link) when it holds no projects. Returns whether it did.
pub(crate) async fn delete_if_empty(state: &AppState, collection_id: &str) -> bool {
    let pool = state.db.pool();
    let count: Result<i64, _> =
        sqlx::query_scalar("SELECT COUNT(*) FROM collection_projects WHERE collection_id = ?1")
            .bind(collection_id)
            .fetch_one(pool)
            .await;
    if !matches!(count, Ok(0)) {
        return false;
    }
    match lima_db::queries::collections::delete_collection(pool, collection_id).await {
        Ok(deleted) => deleted,
        Err(e) => {
            tracing::warn!("Could not remove the empty collection {collection_id}: {e}");
            false
        }
    }
}

#[derive(Debug)]
pub struct RunError {
    pub code: &'static str,
    pub message: String,
}

impl RunError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        RunError {
            code,
            message: message.into(),
        }
    }
}

async fn fetch(
    state: &AppState,
    source: Source,
    id: &str,
    tokens: &TokenSet,
) -> Result<RemoteCollection, RunError> {
    lima_importers::collections::fetch_collection(
        &state.http,
        &CollectionRef {
            source,
            id: id.to_string(),
        },
        Tokens {
            thingiverse: tokens.thingiverse.as_deref(),
            ..Default::default()
        },
    )
    .await
    .map_err(|e| {
        RunError::new(
            "fetch_failed",
            match e {
                ImportError::TokenMissing => {
                    "Thingiverse needs your Thingiverse token: add it on your Profile page."
                        .to_string()
                }
                ImportError::TokenRejected => {
                    "Thingiverse rejected your token: add a new one on your Profile page."
                        .to_string()
                }
                e => format!("Couldn't read the collection: {e}"),
            },
        )
    })
}

/// Drops the owner's Thingiverse token once Thingiverse has refused it.
async fn forget_thingiverse(state: &AppState, tokens: &TokenSet) {
    if let (Some(owner), Some(token)) = (&tokens.owner, &tokens.thingiverse) {
        integrations::forget_rejected(state, owner, integrations::THINGIVERSE_TOKEN, token).await;
    }
}

async fn project_exists(state: &AppState, id: &str) -> bool {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM projects WHERE id = ?1")
        .bind(id)
        .fetch_one(state.db.pool())
        .await
        .unwrap_or(0)
        > 0
}

async fn add_to_collection(state: &AppState, collection_id: &str, project_id: &str) {
    if let Err(e) = lima_db::queries::collections::add_project(
        state.db.pool(),
        collection_id,
        project_id,
        &now_rfc3339(),
    )
    .await
    {
        tracing::warn!("Could not add project {project_id} to collection {collection_id}: {e:?}");
    }
}

/// `user_id` is who the run acts as: the user who started it, else the collection's owner.
async fn run(
    state: &AppState,
    s: &SourceRow,
    job_id: &str,
    selected: Option<HashSet<String>>,
    tokens: TokenSet,
    user_id: Option<&str>,
) -> Result<(), RunError> {
    let pool = state.db.pool();
    let source = parse_source(&s.source)
        .ok_or_else(|| RunError::new("unsupported", format!("Unknown source {}", s.source)))?;
    let remote = fetch(state, source, &s.source_id, &tokens).await?;
    let db_err = |e: sqlx::Error| RunError::new("db_failure", e.to_string());
    let known: HashMap<String, ItemRow> = db::items(pool, &s.id)
        .await
        .map_err(db_err)?
        .into_iter()
        .map(|i| (i.model_id.clone(), i))
        .collect();

    // What to do with each model in the source.
    let mut todo = Vec::new();
    for m in &remote.models {
        match known.get(&m.id) {
            Some(item) if item.excluded => {}
            Some(item) => match &item.project_id {
                Some(pid) if project_exists(state, pid).await => {
                    add_to_collection(state, &s.collection_id, pid).await
                }
                // The user deleted the project this collection imported: don't bring it back.
                _ if item.imported => {
                    let excluded = ItemRow {
                        project_id: None,
                        excluded: true,
                        ..item.clone()
                    };
                    db::upsert_item(pool, &s.id, &excluded)
                        .await
                        .map_err(db_err)?;
                }
                // Failed last time: try again.
                _ => todo.push(m.clone()),
            },
            None if selected.as_ref().is_some_and(|sel| !sel.contains(&m.id)) => {
                let item = ItemRow {
                    model_id: m.id.clone(),
                    model_url: m.url.clone(),
                    name: m.name.clone(),
                    project_id: None,
                    imported: false,
                    excluded: true,
                    last_error: None,
                };
                db::upsert_item(pool, &s.id, &item).await.map_err(db_err)?;
            }
            None => todo.push(m.clone()),
        }
    }
    update(state, job_id, |j| j.total = todo.len());

    for m in todo {
        update(state, job_id, |j| j.current = Some(m.name.clone()));
        let mut item = ItemRow {
            model_id: m.id.clone(),
            model_url: m.url.clone(),
            name: m.name.clone(),
            project_id: None,
            imported: false,
            excluded: false,
            last_error: None,
        };

        if let Some(pid) = db::project_for_url(pool, &m.url).await.map_err(db_err)? {
            add_to_collection(state, &s.collection_id, &pid).await;
            item.project_id = Some(pid);
            db::upsert_item(pool, &s.id, &item).await.map_err(db_err)?;
            update(state, job_id, |j| {
                j.linked += 1;
                j.done += 1;
            });
            continue;
        }

        let result = async {
            let model = lima_importers::fetch_model(
                &state.http,
                &ModelRef {
                    source,
                    id: m.id.clone(),
                },
                Tokens {
                    thingiverse: tokens.thingiverse.as_deref(),
                    ..Default::default()
                },
            )
            .await;
            let model = match model {
                Ok(m) => m,
                Err(e) => {
                    if matches!(e, ImportError::TokenRejected) {
                        forget_thingiverse(state, &tokens).await;
                    }
                    return Err(ModelImportError::Other(e.to_string()));
                }
            };
            let files = lima_importers::collections::default_files(&model);
            let token = if source.downloads_need_login() && !files.is_empty() {
                Some(
                    tokens
                        .bambu
                        .clone()
                        .ok_or(ModelImportError::LoginRequired)?,
                )
            } else {
                None
            };
            let tokens = TokenSet {
                bambu: token,
                ..tokens.clone()
            };
            import_model_now(state, model, files, tokens, user_id).await
        }
        .await;

        match result {
            Ok(pid) => {
                add_to_collection(state, &s.collection_id, &pid).await;
                item.project_id = Some(pid);
                item.imported = true;
                db::upsert_item(pool, &s.id, &item).await.map_err(db_err)?;
                update(state, job_id, |j| {
                    j.imported += 1;
                    j.done += 1;
                });
            }
            Err(ModelImportError::LoginRequired) => {
                // A login a site refused was already dropped from the owner's account (see
                // `ImportTask::forget`), so the collection asks for a new one.
                return Err(RunError::new(
                    "bambu_login_required",
                    "MakerWorld needs a Bambu login to download files. Log in and sync again.",
                ));
            }
            Err(ModelImportError::CaptchaRequired) => {
                return Err(RunError::new(
                    "makerworld_captcha",
                    "MakerWorld wants a captcha. Open the model page in a browser and pass it, then sync again.",
                ));
            }
            Err(ModelImportError::DiskFull) => {
                return Err(RunError::new("insufficient_storage", DISK_FULL_MESSAGE));
            }
            Err(ModelImportError::Other(e)) => {
                tracing::warn!(
                    "Collection {}: importing {} failed: {e}",
                    s.collection_id,
                    m.url
                );
                item.last_error = Some(e.clone());
                db::upsert_item(pool, &s.id, &item).await.map_err(db_err)?;
                update(state, job_id, |j| {
                    j.failed.push(FailedModel {
                        name: m.name.clone(),
                        error: e,
                    });
                    j.done += 1;
                });
            }
        }
    }

    // Models that left the source. An empty answer is more likely a glitch than an emptied
    // collection, so it never removes anything.
    if remote.models.is_empty() && !known.is_empty() {
        return Err(RunError::new(
            "empty_source",
            "The site returned no models; nothing was removed.",
        ));
    }
    if remote.truncated {
        return Ok(());
    }
    let present: HashSet<&str> = remote.models.iter().map(|m| m.id.as_str()).collect();
    for item in known
        .values()
        .filter(|i| !present.contains(i.model_id.as_str()))
    {
        if let Some(pid) = &item.project_id {
            if item.imported {
                remove_project(state, pid, user_id).await;
            } else if let Err(e) = lima_db::queries::collections::remove_project(
                pool,
                &s.collection_id,
                pid,
                &now_rfc3339(),
            )
            .await
            {
                tracing::warn!(
                    "Could not take {pid} out of collection {}: {e:?}",
                    s.collection_id
                );
            }
            update(state, job_id, |j| j.removed += 1);
        }
        db::remove_item(pool, &s.id, &item.model_id)
            .await
            .map_err(db_err)?;
    }
    Ok(())
}

/// Deletes a project this collection imported: to the trash when it's on.
async fn remove_project(state: &AppState, project_id: &str, user_id: Option<&str>) {
    let result = if state.trash_days > 0 {
        crate::trash::trash_project(state, project_id, user_id)
            .await
            .map(|_| ())
            .map_err(|e| format!("{e:?}"))
    } else {
        lima_db::queries::projects_delete::delete_project(state.db.pool(), &state.paths, project_id)
            .await
            .map_err(|e| format!("{e:?}"))
    };
    if let Err(e) = result {
        tracing::warn!(
            "Could not remove project {project_id} after it left its source collection: {e}"
        );
    }
}

/// When a synced collection is next due: `hours` after its last check, or now if never.
pub fn next_sync_at(last_synced_at: Option<&str>, hours: u64) -> OffsetDateTime {
    use time::format_description::well_known::Rfc3339;
    last_synced_at
        .and_then(|t| OffsetDateTime::parse(t, &Rfc3339).ok())
        .map(|t| t + time::Duration::hours(hours as i64))
        .unwrap_or_else(OffsetDateTime::now_utc)
}

/// The tokens a scheduled run of `s` goes by: its owner's. `None` skips the run, because the
/// owner is disabled (it stays due and resumes if they come back). An owner with no token
/// still runs, so what needs a login fails with a message saying so.
pub(crate) async fn scheduled_tokens(state: &AppState, s: &SourceRow) -> Option<TokenSet> {
    let (owner, disabled) = match db::collection_owner(state.db.pool(), &s.collection_id).await {
        Ok(Some(owner)) => owner,
        Ok(None) => return None,
        Err(e) => {
            tracing::warn!("Could not look up the owner of {}: {e}", s.collection_id);
            return None;
        }
    };
    if disabled {
        tracing::debug!(
            "Not syncing collection {}: its owner is disabled",
            s.collection_id
        );
        return None;
    }
    let mut tokens = TokenSet::default();
    match s.source.as_str() {
        "makerworld" => tokens.bambu = crate::routes::bambu::stored_token(state, &owner).await,
        "printables" => {
            tokens.printables =
                integrations::stored(state, &owner, integrations::PRINTABLES_TOKEN).await
        }
        _ => {}
    }
    Some(tokens)
}

/// Every few minutes, syncs the collections that are due (`hours` after their last check).
pub fn spawn_scheduler(state: AppState, hours: u64) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(120)).await;
        let mut tick = tokio::time::interval(Duration::from_secs(600));
        loop {
            tick.tick().await;
            let sources = match db::synced(state.db.pool()).await {
                Ok(s) => s,
                Err(e) => {
                    tracing::error!("Could not list synced collections: {e}");
                    continue;
                }
            };
            let now = OffsetDateTime::now_utc();
            let mut due: Vec<SourceRow> = sources
                .into_iter()
                .filter(|s| next_sync_at(s.last_synced_at.as_deref(), hours) <= now)
                .collect();
            due.sort_by_key(|s| next_sync_at(s.last_synced_at.as_deref(), hours));
            for s in due {
                let Some(tokens) = scheduled_tokens(&state, &s).await else {
                    continue;
                };
                let collection = s.collection_id.clone();
                let job_id = start(&state, s, None, tokens, "scheduled", None).await;
                // One at a time, so the sites aren't hammered.
                while job(&state, &job_id).is_some_and(|j| j.status == "running") {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
                if let Some(j) = job(&state, &job_id) {
                    tracing::info!(
                        "Synced collection {collection}: {} imported, {} linked, {} removed, {} failed{}",
                        j.imported,
                        j.linked,
                        j.removed,
                        j.failed.len(),
                        j.error.map(|e| format!(" ({e})")).unwrap_or_default()
                    );
                }
            }
        }
    });
}
