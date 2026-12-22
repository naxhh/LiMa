use lima_domain::config::Paths;

use tokio::fs::create_dir_all;
use sqlx::{Pool, Sqlite};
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
    let mut tx = pool.begin().await?;
    let project_id = Uuid::new_v4().to_string();

    let project_dir = paths.project_dir(folder_path);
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
