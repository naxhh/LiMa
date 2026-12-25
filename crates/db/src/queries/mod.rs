use sqlx::{Pool, Sqlite};

pub async fn ping(pool: &Pool<Sqlite>) -> Result<i64, sqlx::Error> {
    let (v,) = sqlx::query_as::<_, (i64,)>("SELECT 1;")
        .fetch_one(pool)
        .await?;

    Ok(v)
}

pub mod api_tokens;
pub mod assets;
pub mod bulk;
pub mod collection_sources;
pub mod collections;
pub mod duplicates;
pub mod ignored_folders;
pub mod library_index;
pub mod metadata;
pub mod preferences;
pub mod projects;
pub mod projects_create;
pub mod projects_delete;
pub mod projects_detail;
pub mod projects_import;
pub mod projects_search;
pub mod projects_source;
pub mod projects_summary;
pub mod projects_update;
pub mod search_syntax;
pub mod sessions;
pub mod sync;
pub mod tags;
pub mod trash;
pub mod users;
