//! Each user's interface choices, kept as one JSON object per user.

use sqlx::{Pool, Sqlite};

/// The user's stored JSON object, or `None` when they never chose anything.
pub async fn get(pool: &Pool<Sqlite>, user_id: &str) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT data FROM user_preferences WHERE user_id = ?1")
        .bind(user_id)
        .fetch_optional(pool)
        .await
}

/// Merges the JSON object `changes` into the stored one and returns the result. It is one
/// statement, so two devices changing different fields don't undo each other.
pub async fn merge(
    pool: &Pool<Sqlite>,
    user_id: &str,
    changes: &str,
) -> Result<String, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO user_preferences (user_id, data) VALUES (?1, ?2)
         ON CONFLICT(user_id) DO UPDATE SET data = json_patch(data, excluded.data)
         RETURNING data",
    )
    .bind(user_id)
    .bind(changes)
    .fetch_one(pool)
    .await
}
