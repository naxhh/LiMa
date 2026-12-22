use lima_domain::config::Paths;

use sqlx::{Pool, Sqlite};
use tokio::fs::create_dir_all;
use uuid::Uuid;

pub struct CreatedProject {
    pub id: String,
    pub folder_path: String,
}

// reason: the insert needs every project column as a separate parameter.
#[allow(clippy::too_many_arguments)]
pub async fn create_project(
    pool: &Pool<Sqlite>,
    paths: &Paths,
    name: &str,
    folder_path: &str,
    description: &str,
    main_image_id: Option<&str>,
    tags: &[String],
    created_by: Option<&str>,
    now: &str,
) -> Result<CreatedProject, sqlx::Error> {
    // An empty or traversal-like folder would map the project onto the library itself.
    let project_dir = paths.checked_project_dir(folder_path).ok_or_else(|| {
        sqlx::Error::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("Invalid project folder: {folder_path:?}"),
        ))
    })?;
    let mut tx = pool.begin().await?;
    let project_id = Uuid::new_v4().to_string();

    create_dir_all(&project_dir).await.map_err(|e| {
        sqlx::Error::Io(std::io::Error::other(format!(
            "Failed to create project directory: {}",
            e
        )))
    })?;

    sqlx::query(
        r#"INSERT INTO projects (id, folder_path, name, description, main_image_id, created_at, updated_at, last_scanned_at, created_by) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, NULL, ?7)"#,
    )
    .bind(&project_id)
    .bind(folder_path)
    .bind(name)
    .bind(description)
    .bind(main_image_id)
    .bind(now)
    .bind(created_by)
    .execute(&mut *tx)
    .await?;

    if !tags.is_empty() {
        let tag_ids = crate::queries::tags::ensure_tags(&mut tx, tags, now).await?;
        crate::queries::tags::set_project_tags(&mut tx, &project_id, &tag_ids).await?;
    }

    tx.commit().await?;

    Ok(CreatedProject {
        id: project_id,
        folder_path: folder_path.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Db;

    #[tokio::test]
    async fn rejects_a_folder_that_is_not_a_single_plain_name() {
        let dir = std::env::temp_dir().join(format!("lima-db-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("library")).unwrap();
        let db = Db::connect(&format!("sqlite:{}?mode=rwc", dir.join("t.db").display()))
            .await
            .unwrap();
        db.migrate().await.unwrap();
        let library = dir.join("library").display().to_string();
        let paths = Paths::from_lookup(|k| (k == "LIMA_LIBRARY_DIR").then(|| library.clone()));

        for folder in ["", ".", "..", "/", "/tmp/x", "a/b", "../x"] {
            let res = create_project(
                db.pool(),
                &paths,
                "n",
                folder,
                "",
                None,
                &[],
                None,
                "2026-12-22T00:00:00Z",
            )
            .await;
            assert!(res.is_err(), "{folder:?} should be rejected");
        }
        let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM projects")
            .fetch_one(db.pool())
            .await
            .unwrap();
        assert_eq!(rows, 0);
        assert!(!dir.join("x").exists() && !dir.join("library/x").exists());

        let ok = create_project(
            db.pool(),
            &paths,
            "Benchy",
            "benchy",
            "",
            None,
            &[],
            None,
            "2026-12-22T00:00:00Z",
        )
        .await
        .unwrap();
        assert_eq!(ok.folder_path, "benchy");
        assert!(dir.join("library/benchy").is_dir());
        let _ = std::fs::remove_dir_all(dir);
    }
}
