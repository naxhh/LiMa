//! Updating an existing project in place: from a downloaded import bundle, or from
//! another copy in the library (the manual "update from this copy" action).
//!
//! Files that are not in the import/copy stay; a file with the same name is replaced
//! only when its content differs (by hash). Replaced files go to the trash when it is on.

use std::collections::HashMap;
use std::path::Path;

use lima_db::queries::projects_detail::{self, ProjectAssetRow, ProjectDetailRow};
use lima_domain::disk::DiskFull;
use lima_domain::models::bundle::FileMeta;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::state::AppState;

#[derive(Debug, Default)]
pub struct MergeOutcome {
    /// Files the project didn't have.
    pub added: usize,
    /// Files with the same name but different content.
    pub replaced: usize,
    /// Files whose content was already the same.
    pub unchanged: usize,
}

#[derive(Debug)]
pub enum MergeError {
    ProjectNotFound,
    BundleNotFound,
    EmptyBundle,
    MissingFile(String),
    DiskFull(DiskFull),
    Io(String),
    Db(sqlx::Error),
}

impl std::fmt::Display for MergeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MergeError::ProjectNotFound => write!(f, "project not found"),
            MergeError::BundleNotFound => write!(f, "bundle not found"),
            MergeError::EmptyBundle => write!(f, "the import has no files"),
            MergeError::MissingFile(name) => write!(f, "missing file in the import: {name}"),
            MergeError::DiskFull(e) => write!(f, "{e}"),
            MergeError::Io(e) => write!(f, "filesystem error: {e}"),
            MergeError::Db(e) => write!(f, "database error: {e}"),
        }
    }
}

impl From<sqlx::Error> for MergeError {
    fn from(e: sqlx::Error) -> Self {
        MergeError::Db(e)
    }
}

impl From<DiskFull> for MergeError {
    fn from(e: DiskFull) -> Self {
        MergeError::DiskFull(e)
    }
}

impl From<std::io::Error> for MergeError {
    fn from(e: std::io::Error) -> Self {
        MergeError::Io(e.to_string())
    }
}

fn project_not_found(e: projects_detail::GetProjectError) -> MergeError {
    match e {
        projects_detail::GetProjectError::NotFound => MergeError::ProjectNotFound,
        projects_detail::GetProjectError::Db(e) => MergeError::Db(e),
    }
}

async fn hash(path: &Path) -> Option<String> {
    let path = path.to_path_buf();
    match tokio::task::spawn_blocking(move || lima_indexer::hash::hash_file(&path)).await {
        Ok(Ok(hash)) => Some(hash),
        _ => None,
    }
}

fn same_content(a: Option<&str>, b: Option<&str>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a == b)
}

/// Turns a bundle into a patch for `project_id`: new files are added, a file with the
/// same name replaces the old one only when its hash differs, all other files stay.
/// Returns the project's assets after the merge (so thumbnails and the cover can follow).
pub async fn update_from_bundle(
    state: &AppState,
    project_id: &str,
    bundle_id: &str,
) -> Result<(Vec<ProjectAssetRow>, MergeOutcome), MergeError> {
    let project = projects_detail::get_project(state.db.pool(), project_id)
        .await
        .map_err(project_not_found)?;
    let bundle_dir = state
        .paths
        .bundle(bundle_id)
        .ok_or(MergeError::BundleNotFound)?;
    let meta = crate::bundles::read_bundle_meta(&bundle_dir)
        .await
        .map_err(|e| MergeError::Io(e.to_string()))?;
    if meta.files.is_empty() {
        return Err(MergeError::EmptyBundle);
    }

    let project_dir = state.paths.project_dir(&project.folder_path);
    // Before the first file is replaced, so a refusal leaves the project as it was.
    let sizes: Vec<u64> = meta.files.iter().map(|f| f.size.max(0) as u64).collect();
    state.disk.check_move(&bundle_dir, &project_dir, &sizes)?;
    let existing = projects_detail::get_project_assets(state.db.pool(), project_id).await?;
    let mut by_path: HashMap<String, ProjectAssetRow> = existing
        .into_iter()
        .map(|a| (a.file_path.clone(), a))
        .collect();
    let mut rows = Vec::with_capacity(meta.files.len());
    let mut outcome = MergeOutcome::default();

    for file in meta.files {
        let src = bundle_dir.join(&file.name);
        if tokio::fs::metadata(&src).await.is_err() {
            return Err(MergeError::MissingFile(file.name));
        }
        let dst = project_dir.join(&file.name);
        let old = by_path.remove(&file.name);
        let new_hash = match file.checksum.clone() {
            Some(hash) => Some(hash),
            None => hash(&src).await,
        };

        let old_hash = match &old {
            Some(asset) => match asset.file_hash.clone() {
                Some(hash) => Some(hash),
                None => hash(&dst).await,
            },
            None if tokio::fs::metadata(&dst).await.is_ok() => hash(&dst).await,
            None => None,
        };

        if same_content(old_hash.as_deref(), new_hash.as_deref())
            && tokio::fs::metadata(&dst).await.is_ok()
        {
            outcome.unchanged += 1;
            // An unindexed file that happens to match still gets its asset row.
            rows.push(match old {
                Some(asset) => asset,
                None => upsert_asset(state, project_id, &file).await?,
            });
            continue;
        }

        if let Some(asset) = &old {
            replace_asset(state, project_id, asset, &dst).await?;
            outcome.replaced += 1;
        } else if tokio::fs::metadata(&dst).await.is_ok() {
            // The file exists but was never indexed; replacing it is the requested update.
            tokio::fs::remove_file(&dst).await?;
            outcome.replaced += 1;
        } else {
            outcome.added += 1;
        }

        if let Some(parent) = dst.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        move_file(&src, &dst).await?;
        rows.push(upsert_asset(state, project_id, &file).await?);
    }

    Ok((rows, outcome))
}

async fn replace_asset(
    state: &AppState,
    project_id: &str,
    asset: &ProjectAssetRow,
    dst: &Path,
) -> Result<(), MergeError> {
    if state.trash_days > 0 {
        crate::trash::trash_file(state, project_id, &asset.id, None)
            .await
            .map_err(|e| MergeError::Io(format!("could not trash the replaced file: {e:?}")))?;
    } else if let Err(e) =
        lima_db::queries::assets::delete_asset(state.db.pool(), &state.paths, project_id, &asset.id)
            .await
    {
        // The file may already be gone; only its index row is left to drop then.
        if tokio::fs::metadata(dst).await.is_ok() {
            return Err(MergeError::Io(format!(
                "could not delete the replaced file: {e}"
            )));
        }
        sqlx::query(
            "UPDATE projects SET main_image_id = NULL WHERE id = ?1 AND main_image_id = ?2",
        )
        .bind(project_id)
        .bind(&asset.id)
        .execute(state.db.pool())
        .await?;
        sqlx::query("DELETE FROM assets WHERE id = ?1 AND project_id = ?2")
            .bind(&asset.id)
            .bind(project_id)
            .execute(state.db.pool())
            .await?;
    }
    // The trash path may already have moved it; the delete path removes it.
    let _ = tokio::fs::remove_file(dst).await;
    Ok(())
}

async fn upsert_asset(
    state: &AppState,
    project_id: &str,
    file: &FileMeta,
) -> Result<ProjectAssetRow, MergeError> {
    let id = lima_db::queries::projects_import::upsert_asset(
        state.db.pool(),
        project_id,
        file,
        &crate::backups::now(),
    )
    .await?;
    Ok(ProjectAssetRow {
        id,
        file_path: file.name.clone(),
        kind: file.kind.clone(),
        size_bytes: file.size,
        file_hash: file.checksum.clone(),
    })
}

/// Copies `source_id`'s files and metadata onto `keep_id`. Existing files in the kept
/// project stay; same-name files are replaced only when their content differs.
pub async fn update_from_project(
    state: &AppState,
    keep_id: &str,
    source_id: &str,
) -> Result<MergeOutcome, MergeError> {
    if keep_id == source_id {
        return Err(MergeError::Io(
            "a project can't be updated from itself".into(),
        ));
    }
    let keep = projects_detail::get_project(state.db.pool(), keep_id)
        .await
        .map_err(project_not_found)?;
    let source = projects_detail::get_project(state.db.pool(), source_id)
        .await
        .map_err(project_not_found)?;
    let keep_dir = state.paths.project_dir(&keep.folder_path);
    let source_dir = state.paths.project_dir(&source.folder_path);

    let existing = projects_detail::get_project_assets(state.db.pool(), keep_id).await?;
    let mut by_path: HashMap<String, ProjectAssetRow> = existing
        .into_iter()
        .map(|a| (a.file_path.clone(), a))
        .collect();
    let mut outcome = MergeOutcome::default();
    let keep_cover = keep.main_image_id.clone();
    let mut replaced_cover: Option<String> = None;

    let copied = projects_detail::get_project_assets(state.db.pool(), source_id).await?;
    let needed = copied
        .iter()
        .filter(|a| {
            let kept = by_path.get(&a.file_path);
            !same_content(
                kept.and_then(|k| k.file_hash.as_deref()),
                a.file_hash.as_deref(),
            )
        })
        .map(|a| a.size_bytes.max(0) as u64)
        .sum();
    state.disk.check(&state.paths.library, needed)?;

    for asset in copied {
        let from = source_dir.join(&asset.file_path);
        if tokio::fs::metadata(&from).await.is_err() {
            continue;
        }
        let to = keep_dir.join(&asset.file_path);
        let old = by_path.remove(&asset.file_path);
        let new_hash = match asset.file_hash.clone() {
            Some(hash) => Some(hash),
            None => hash(&from).await,
        };
        let old_hash = match &old {
            Some(kept) => match kept.file_hash.clone() {
                Some(hash) => Some(hash),
                None => hash(&to).await,
            },
            None if tokio::fs::metadata(&to).await.is_ok() => hash(&to).await,
            None => None,
        };

        if same_content(old_hash.as_deref(), new_hash.as_deref())
            && tokio::fs::metadata(&to).await.is_ok()
        {
            outcome.unchanged += 1;
            continue;
        }

        let was_cover = keep_cover.as_deref() == old.as_ref().map(|a| a.id.as_str());
        if let Some(kept) = &old {
            replace_asset(state, keep_id, kept, &to).await?;
            outcome.replaced += 1;
        } else if tokio::fs::metadata(&to).await.is_ok() {
            tokio::fs::remove_file(&to).await?;
            outcome.replaced += 1;
        } else {
            outcome.added += 1;
        }

        if let Some(parent) = to.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        tokio::fs::copy(&from, &to).await?;
        let meta = file_meta(&to, &asset.file_path, &asset.kind).await?;
        let new_id = lima_db::queries::projects_import::upsert_asset(
            state.db.pool(),
            keep_id,
            &meta,
            &crate::backups::now(),
        )
        .await?;
        if was_cover {
            replaced_cover = Some(new_id);
        }
    }

    // A replaced cover keeps pointing at the updated picture when the copy has no cover of its own.
    if let Some(cover) = replaced_cover {
        lima_db::queries::projects_update::set_main_image(
            state.db.pool(),
            keep_id,
            &cover,
            &crate::backups::now(),
        )
        .await?;
    }
    apply_copy_metadata(state, &keep, &source, keep_id, source_id).await?;
    Ok(outcome)
}

/// Description, source link and cover from the copy; name, collections and favourite stay.
async fn apply_copy_metadata(
    state: &AppState,
    keep: &ProjectDetailRow,
    source: &ProjectDetailRow,
    keep_id: &str,
    source_id: &str,
) -> Result<(), MergeError> {
    let now = crate::backups::now();
    if !source.description.trim().is_empty() && source.description != keep.description {
        sqlx::query("UPDATE projects SET description = ?2, updated_at = ?3 WHERE id = ?1")
            .bind(keep_id)
            .bind(&source.description)
            .bind(&now)
            .execute(state.db.pool())
            .await?;
    }
    if let Some(url) = source.source_url.as_deref() {
        lima_db::queries::projects_source::set_project_source(
            state.db.pool(),
            keep_id,
            url,
            source.source_author.as_deref(),
            source.source_license.as_deref(),
        )
        .await?;
    }
    if let Some(cover_id) = source.main_image_id.as_deref() {
        let cover_hash: Option<Option<String>> =
            sqlx::query_scalar("SELECT file_hash FROM assets WHERE id = ?1 AND project_id = ?2")
                .bind(cover_id)
                .bind(source_id)
                .fetch_optional(state.db.pool())
                .await?;
        if let Some(Some(hash)) = cover_hash {
            let mine: Option<String> = sqlx::query_scalar(
                "SELECT id FROM assets WHERE project_id = ?1 AND file_hash = ?2 LIMIT 1",
            )
            .bind(keep_id)
            .bind(hash)
            .fetch_optional(state.db.pool())
            .await?;
            if let Some(mine) = mine
                && keep.main_image_id.as_deref() != Some(mine.as_str())
            {
                lima_db::queries::projects_update::set_main_image(
                    state.db.pool(),
                    keep_id,
                    &mine,
                    &now,
                )
                .await?;
            }
        }
    }
    Ok(())
}

/// Metadata from an import: description, source link and tags when they changed.
/// The name, collections and favourite status are left alone.
pub async fn apply_import_metadata(
    state: &AppState,
    project_id: &str,
    description: Option<&str>,
    tags: &[String],
    model: &lima_importers::RemoteModel,
) -> Result<(), MergeError> {
    let project = projects_detail::get_project(state.db.pool(), project_id)
        .await
        .map_err(project_not_found)?;
    let now = crate::backups::now();
    if let Some(description) = description.map(str::trim).filter(|d| !d.is_empty())
        && description != project.description
    {
        sqlx::query("UPDATE projects SET description = ?2, updated_at = ?3 WHERE id = ?1")
            .bind(project_id)
            .bind(description)
            .bind(&now)
            .execute(state.db.pool())
            .await?;
    }
    let source_changed = project.source_url.as_deref() != Some(model.url.as_str())
        || project.source_author.as_deref() != model.author.as_deref()
        || project.source_license.as_deref() != model.license.as_deref();
    if !model.url.trim().is_empty() && source_changed {
        lima_db::queries::projects_source::set_project_source(
            state.db.pool(),
            project_id,
            &model.url,
            model.author.as_deref(),
            model.license.as_deref(),
        )
        .await?;
    }
    let tags: Vec<String> = tags
        .iter()
        .filter_map(|t| lima_domain::models::tag::normalize_tag_name(t))
        .collect();
    if !tags.is_empty() {
        lima_db::queries::bulk::add_tags(state.db.pool(), &[project_id.to_string()], &tags, &now)
            .await?;
    }
    Ok(())
}

async fn file_meta(path: &Path, name: &str, kind: &str) -> Result<FileMeta, MergeError> {
    let metadata = tokio::fs::metadata(path).await?;
    let mtime = metadata
        .modified()
        .ok()
        .and_then(|t| OffsetDateTime::from(t).format(&Rfc3339).ok());
    Ok(FileMeta {
        name: name.to_string(),
        size: metadata.len() as i64,
        mtime,
        mime: crate::bundles::guess_mime(name),
        kind: kind.to_string(),
        checksum: hash(path).await,
    })
}

async fn move_file(src: &Path, dst: &Path) -> Result<(), MergeError> {
    match tokio::fs::rename(src, dst).await {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
            tokio::fs::copy(src, dst).await?;
            tokio::fs::remove_file(src).await?;
            Ok(())
        }
        Err(e) => Err(e.into()),
    }
}
