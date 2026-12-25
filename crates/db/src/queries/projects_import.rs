use lima_domain::disk::{DiskFull, DiskGuard};
use lima_domain::models::bundle::BundleMeta;
use serde_json;
use sqlx::Pool;
use std::path::{Path, PathBuf};
use tokio::fs;

use crate::queries::projects_detail::ProjectAssetRow;

#[derive(Debug)]
pub enum ImportFromBundleError {
    BundleNotFound,
    MetaNotFound,
    ProjectNotFound,
    MissingFile { name: String },
    Conflict { name: String },
    DiskFull(DiskFull),
    FileSystemError(String),
    DatabaseError(sqlx::Error),
}

/*impl From<sqlx::Error> for ImportFromBundleError {
    fn from(err: sqlx::Error) -> Self {
        sqlx::Error::RowNotFound => ImportFromBundleError::BundleNotFound,
        e => ImportFromBundleError::DatabaseError(err)
    }
}*/

impl std::fmt::Display for ImportFromBundleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImportFromBundleError::BundleNotFound => write!(f, "Bundle not found"),
            ImportFromBundleError::MetaNotFound => write!(f, "Missing meta file in bundle"),
            ImportFromBundleError::ProjectNotFound => write!(f, "Project not found"),
            ImportFromBundleError::MissingFile { name } => {
                write!(f, "Missing file in bundle: {}", name)
            }
            ImportFromBundleError::Conflict { name } => {
                write!(f, "Conflict with existing file: {}", name)
            }
            ImportFromBundleError::DiskFull(e) => write!(f, "{}", e),
            ImportFromBundleError::DatabaseError(e) => write!(f, "Database error: {}", e),
            ImportFromBundleError::FileSystemError(e) => write!(f, "File system error: {}", e),
        }
    }
}

pub async fn import_assets_from_bundle(
    pool: &Pool<sqlx::Sqlite>,
    paths: &lima_domain::config::Paths,
    project_id: &str,
    bundle_id: &str,
    disk: &DiskGuard,
) -> Result<Vec<ProjectAssetRow>, ImportFromBundleError> {
    let bundle_folder = paths
        .bundle(bundle_id)
        .ok_or(ImportFromBundleError::BundleNotFound)?;

    if !fs::metadata(&bundle_folder).await.is_ok() {
        return Err(ImportFromBundleError::BundleNotFound);
    }

    let meta = match get_bundle_meta_file(&bundle_folder).await {
        Some(meta) => meta,
        None => return Err(ImportFromBundleError::MetaNotFound),
    };

    if meta.files.is_empty() {
        fs::remove_dir_all(&bundle_folder).await.ok();
        return Ok(vec![]);
    }

    let project = match crate::queries::projects_detail::get_project(pool, project_id).await {
        Ok(proj) => proj,
        Err(crate::queries::projects_detail::GetProjectError::NotFound) => {
            return Err(ImportFromBundleError::ProjectNotFound);
        }
        Err(_) => {
            return Err(ImportFromBundleError::DatabaseError(
                sqlx::Error::RowNotFound,
            ));
        }
    };

    // We assume if project exists folder structure is valid.
    let project_dir = paths.project_dir(&project.folder_path);
    let mut moved_files: Vec<PathBuf> = Vec::with_capacity(meta.files.len());
    let mut built_assets: Vec<ProjectAssetRow> = Vec::with_capacity(meta.files.len());

    let mut transaction = pool
        .begin()
        .await
        .map_err(ImportFromBundleError::DatabaseError)?;

    for file_info in &meta.files {
        // check if file exists in bundle
        let src = bundle_folder.join(&file_info.name);
        if fs::metadata(&src).await.is_err() {
            rollback_imported_files(&moved_files).await;
            let _ = transaction.rollback().await;
            return Err(ImportFromBundleError::MissingFile {
                name: file_info.name.clone(),
            });
        }

        // Ensure we don't replace existing files. We want to respect what is in the folders already.
        let dst = project_dir.join(&file_info.name);
        if fs::metadata(&dst).await.is_ok() {
            rollback_imported_files(&moved_files).await;
            let _ = transaction.rollback().await;
            return Err(ImportFromBundleError::Conflict {
                name: file_info.name.clone(),
            });
        }

        // Extracted archives keep their folders.
        if let Some(parent) = dst.parent()
            && let Err(e) = fs::create_dir_all(parent).await
        {
            rollback_imported_files(&moved_files).await;
            let _ = transaction.rollback().await;
            return Err(ImportFromBundleError::FileSystemError(e.to_string()));
        }

        let renamed = match fs::rename(&src, &dst).await {
            // The library is another mount, for this file and the rest: they are copied. Check
            // the space before the first one, while the bundle is still whole.
            Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
                if moved_files.is_empty() {
                    let sizes: Vec<u64> = meta.files.iter().map(|f| f.size.max(0) as u64).collect();
                    if let Err(e) = disk.check_move(&bundle_folder, &project_dir, &sizes) {
                        let _ = transaction.rollback().await;
                        return Err(ImportFromBundleError::DiskFull(e));
                    }
                }
                copy_and_remove(&src, &dst).await
            }
            other => other,
        };
        if let Err(e) = renamed {
            rollback_imported_files(&moved_files).await;
            let _ = transaction.rollback().await;
            return Err(ImportFromBundleError::FileSystemError(e.to_string()));
        }

        moved_files.push(dst);

        let asset_id = uuid::Uuid::new_v4().to_string();

        sqlx::query(
        r#"
            INSERT INTO assets (
              id, project_id, file_path, kind, size_bytes, mtime, mime, file_hash, created_at, updated_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ON CONFLICT(project_id, file_path) DO UPDATE SET
              kind = excluded.kind,
              size_bytes = excluded.size_bytes,
              mtime = excluded.mtime,
              mime = excluded.mime,
              file_hash = excluded.file_hash,
              updated_at = excluded.updated_at
            "#,
        )
        .bind(&asset_id)
        .bind(&project.id)
        .bind(&file_info.name)
        .bind(&file_info.kind)
        .bind(file_info.size)
        .bind(file_info.mtime.as_deref().unwrap_or(""))
        .bind(&file_info.mime)
        .bind(file_info.checksum.as_deref())
        .bind(&meta.uploaded_at)
        .bind(&meta.uploaded_at)
        .execute(&mut *transaction)
        .await
        .map_err(ImportFromBundleError::DatabaseError)?;

        built_assets.push(ProjectAssetRow {
            id: asset_id,
            file_path: file_info.name.clone(),
            kind: file_info.kind.clone(),
            size_bytes: file_info.size,
            file_hash: file_info.checksum.clone(),
        });
    }

    if let Err(e) = transaction.commit().await {
        rollback_imported_files(&moved_files).await;
        return Err(ImportFromBundleError::DatabaseError(e));
    }

    // Ignore the error. Files have been imported correctly and the hourly cleanup removes what is left.
    let _ = fs::remove_dir_all(&bundle_folder).await.ok();

    Ok(built_assets)
}

/// Inserts or updates one file (same project + path) and returns its asset id.
pub async fn upsert_asset(
    pool: &Pool<sqlx::Sqlite>,
    project_id: &str,
    file: &lima_domain::models::bundle::FileMeta,
    now: &str,
) -> Result<String, sqlx::Error> {
    let asset_id = uuid::Uuid::new_v4().to_string();
    sqlx::query(
        r#"
        INSERT INTO assets (id, project_id, file_path, kind, size_bytes, mtime, mime, file_hash, created_at, updated_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)
        ON CONFLICT(project_id, file_path) DO UPDATE SET
          kind = excluded.kind,
          size_bytes = excluded.size_bytes,
          mtime = excluded.mtime,
          mime = excluded.mime,
          file_hash = excluded.file_hash,
          updated_at = excluded.updated_at
        "#,
    )
    .bind(&asset_id)
    .bind(project_id)
    .bind(&file.name)
    .bind(&file.kind)
    .bind(file.size)
    .bind(file.mtime.as_deref().unwrap_or(""))
    .bind(&file.mime)
    .bind(file.checksum.as_deref())
    .bind(now)
    .execute(pool)
    .await?;
    sqlx::query_scalar("SELECT id FROM assets WHERE project_id = ?1 AND file_path = ?2")
        .bind(project_id)
        .bind(&file.name)
        .fetch_one(pool)
        .await
}

async fn get_bundle_meta_file(bundle_folder: &Path) -> Option<BundleMeta> {
    let meta_path = bundle_folder.join("meta.json");
    let meta_data = fs::read_to_string(meta_path).await.ok()?;
    let bundle_meta: BundleMeta = serde_json::from_str(&meta_data).ok()?;
    Some(bundle_meta)
}

async fn copy_and_remove(src: &Path, dst: &Path) -> Result<(), std::io::Error> {
    // A copy gets the current date; keep the original one.
    let modified = fs::metadata(src).await.and_then(|m| m.modified()).ok();
    fs::copy(src, dst).await?;
    if let Some(time) = modified
        && let Ok(file) = std::fs::File::options().write(true).open(dst)
    {
        let _ = file.set_modified(time);
    }
    fs::remove_file(src).await
}

async fn rollback_imported_files(moved_files: &[PathBuf]) {
    for file_path in moved_files.iter() {
        let _ = fs::remove_file(file_path).await;
    }
}

// /dev/shm is another file system than the temp folder, so files are copied, not renamed.
#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use lima_domain::config::Paths;
    use lima_domain::models::bundle::FileMeta;

    #[tokio::test]
    async fn no_room_in_the_library_leaves_the_bundle_whole() {
        let id = uuid::Uuid::new_v4();
        let library = std::env::temp_dir().join(format!("lima-db-test-{id}"));
        let state = Path::new("/dev/shm").join(format!("lima-db-test-{id}"));
        let paths = Paths::from_lookup(|key| match key {
            "LIMA_LIBRARY_DIR" => Some(library.display().to_string()),
            "LIMA_STATE_DIR" => Some(state.display().to_string()),
            _ => None,
        });
        std::fs::create_dir_all(&library).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        let db = crate::Db::connect(&paths.database_url).await.unwrap();
        db.migrate().await.unwrap();
        let now = "2026-12-25T00:00:00Z";
        let project = crate::queries::projects_create::create_project(
            db.pool(),
            &paths,
            "Boat",
            "boat",
            "",
            None,
            &[],
            None,
            now,
        )
        .await
        .unwrap();

        let bundle_id = uuid::Uuid::new_v4().to_string();
        let bundle = paths.bundle(&bundle_id).unwrap();
        std::fs::create_dir_all(&bundle).unwrap();
        let file = |name: &str| FileMeta {
            name: name.into(),
            size: 5,
            mtime: None,
            mime: "model/stl".into(),
            kind: "model".into(),
            checksum: None,
        };
        let meta = BundleMeta {
            uploaded_at: now.into(),
            files: vec![file("a.stl"), file("b.stl")],
        };
        for f in &meta.files {
            std::fs::write(bundle.join(&f.name), "solid").unwrap();
        }
        std::fs::write(
            bundle.join("meta.json"),
            serde_json::to_string(&meta).unwrap(),
        )
        .unwrap();

        // Room for one of the two files.
        let import = async |free| {
            let disk = DiskGuard::with_free_space(100, move |_| Some(free));
            import_assets_from_bundle(db.pool(), &paths, &project.id, &bundle_id, &disk).await
        };
        let err = import(105).await.unwrap_err();
        assert!(
            matches!(err, ImportFromBundleError::DiskFull(e) if e.needed == 10 && e.available == 5),
            "{err}"
        );
        assert!(bundle.join("a.stl").exists() && bundle.join("b.stl").exists());
        assert!(!library.join("boat/a.stl").exists());

        // Once there is room, the same bundle imports.
        assert_eq!(import(110).await.unwrap().len(), 2);
        assert!(library.join("boat/a.stl").exists() && library.join("boat/b.stl").exists());
        assert!(!bundle.exists());
        let _ = std::fs::remove_dir_all(library);
        let _ = std::fs::remove_dir_all(state);
    }
}
