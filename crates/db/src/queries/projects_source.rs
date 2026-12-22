use sqlx::{Pool, Sqlite};

/// Records where an imported project came from.
pub async fn set_project_source(
    pool: &Pool<Sqlite>,
    project_id: &str,
    url: &str,
    author: Option<&str>,
    license: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(r#"UPDATE projects SET source_url = ?2, source_author = ?3, source_license = ?4 WHERE id = ?1"#)
        .bind(project_id)
        .bind(url)
        .bind(author)
        .bind(license)
        .execute(pool)
        .await?;
    Ok(())
}

/// A project whose `source_url` matches one of the `LIKE` patterns (see
/// `ModelRef::url_like_patterns`), if the library has one.
pub async fn project_for_url_patterns(
    pool: &Pool<Sqlite>,
    patterns: &[String],
) -> Result<Option<String>, sqlx::Error> {
    let patterns = serde_json::to_string(patterns).unwrap_or_else(|_| "[]".into());
    sqlx::query_scalar(
        "SELECT id FROM projects WHERE source_url IS NOT NULL
           AND EXISTS (SELECT 1 FROM json_each(?1) p WHERE projects.source_url LIKE p.value)
         ORDER BY created_at LIMIT 1",
    )
    .bind(patterns)
    .fetch_optional(pool)
    .await
}
