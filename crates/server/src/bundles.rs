//! Bundles: files staged under `<state>/bundles/<id>/` with a `meta.json`, before they're
//! imported into a project (uploads, URL imports, extracted zips).

use std::collections::HashSet;
use std::io::Error;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lima_domain::config::Paths;
use lima_domain::models::asset::asset_kind;
use lima_domain::models::bundle::{BundleMeta, FileMeta};
use time::OffsetDateTime;
use tokio::{fs, io::AsyncWriteExt};

/// Creates a bundle with no files yet and returns its id. Files arrive one at a time
/// (`POST /api/bundles/new`, then resumable uploads).
pub async fn create(paths: &Paths) -> std::io::Result<String> {
    let id = uuid::Uuid::new_v4().to_string();
    let dir = paths.bundle(&id).expect("generated bundle ids are UUIDs");
    fs::create_dir_all(&dir).await?;
    write_bundle_meta(&dir, Vec::new()).await?;
    Ok(id)
}

/// Deletes bundles nobody imported: nothing was added to them for
/// [`MAX_AGE_HOURS`](crate::uploads::MAX_AGE_HOURS), and no upload in `in_use` will still finish
/// into them. Returns how many went.
pub async fn cleanup(paths: &Paths, in_use: &HashSet<String>) -> std::io::Result<usize> {
    let mut entries = match fs::read_dir(paths.bundles()).await {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e),
    };
    let max_age = Duration::from_secs(crate::uploads::MAX_AGE_HOURS as u64 * 3600);
    let mut removed = 0;
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(dir) = paths.bundle(&name).filter(|_| !in_use.contains(&name)) else {
            continue;
        };
        // A folder's date changes whenever a file joins or leaves it.
        let idle = match entry.metadata().await.and_then(|m| m.modified()) {
            Ok(modified) => modified.elapsed().unwrap_or_default(),
            Err(_) => continue,
        };
        if idle < max_age {
            continue;
        }
        match fs::remove_dir_all(&dir).await {
            Ok(()) => removed += 1,
            Err(e) => tracing::warn!("Could not remove the abandoned bundle {name}: {e}"),
        }
    }
    Ok(removed)
}

/// A plain file name: no paths, no `..`.
pub fn sanitize_filename(name: &str) -> Option<String> {
    if name.is_empty()
        || name.contains("..")
        || name.contains('/')
        || name.contains('\\')
        || name.contains('\0')
    {
        return None;
    }
    Some(name.to_string())
}

pub async fn write_bundle_meta(bundle_dir: &Path, files: Vec<FileMeta>) -> Result<(), Error> {
    let meta = BundleMeta {
        uploaded_at: OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_else(|_| "unknown".to_string()),
        files,
    };
    let json = serde_json::to_vec_pretty(&meta).map_err(|e| Error::other(e.to_string()))?;
    let mut file = fs::File::create(bundle_dir.join("meta.json")).await?;
    file.write_all(&json).await?;
    file.flush().await?;
    Ok(())
}

/// The bundle's current `meta.json`; empty when it hasn't been written yet.
pub async fn read_bundle_meta(bundle_dir: &Path) -> std::io::Result<BundleMeta> {
    match fs::read(bundle_dir.join("meta.json")).await {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| Error::other(e.to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BundleMeta {
            uploaded_at: String::new(),
            files: Vec::new(),
        }),
        Err(e) => Err(e),
    }
}

/// The metadata of a file already in a bundle folder (downloaded or extracted), stored as `name`.
pub async fn file_meta(path: PathBuf, name: &str) -> std::io::Result<FileMeta> {
    let file = fs::File::open(&path).await?;
    let size = file.metadata().await?.len() as i64;
    Ok(FileMeta {
        name: name.to_string(),
        size,
        mtime: extract_mtime(&file).await.ok(),
        mime: guess_mime(name),
        kind: asset_kind(name).to_string(),
        checksum: compute_checksum(path).await.ok(),
    })
}

pub fn guess_mime(path: &str) -> String {
    mime_guess::MimeGuess::from_path(path)
        .first_or_octet_stream()
        .to_string()
}

/// Sets an uploaded file's modification date to the one the browser reported.
pub(crate) async fn keep_original_date(file: &mut fs::File, ms: u64, name: &str) {
    let time = std::time::UNIX_EPOCH + std::time::Duration::from_millis(ms);
    // Pending writes would bump the date again.
    let result = match file.flush().await {
        Ok(()) => match file.try_clone().await {
            Ok(f) => f.into_std().await.set_modified(time),
            Err(e) => Err(e),
        },
        Err(e) => Err(e),
    };
    if let Err(e) = result {
        tracing::debug!("Could not keep the original date of {name}: {e}");
    }
}

async fn extract_mtime(file: &fs::File) -> Result<String, Error> {
    let metadata = file.metadata().await?;
    OffsetDateTime::from(metadata.modified()?)
        .format(&time::format_description::well_known::Rfc3339)
        .map_err(|e| Error::other(format!("Failed to format mtime: {e}")))
}

async fn compute_checksum(path: PathBuf) -> Result<String, Error> {
    tokio::task::spawn_blocking(move || lima_indexer::hash::hash_file(&path))
        .await
        .map_err(|e| Error::other(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::sanitize_filename;

    #[test]
    fn only_plain_file_names() {
        assert_eq!(
            sanitize_filename("benchy.stl").as_deref(),
            Some("benchy.stl")
        );
        assert_eq!(sanitize_filename("../x"), None);
        assert_eq!(sanitize_filename("a/b.stl"), None);
        assert_eq!(sanitize_filename(""), None);
    }
}
