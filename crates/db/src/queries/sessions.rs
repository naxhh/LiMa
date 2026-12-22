//! Login sessions. `id` is the hash of the cookie token, never the token itself.

use sqlx::{Pool, Sqlite};

use super::users::{COLUMNS, UserRow};

pub struct NewSession<'a> {
    pub id: &'a str,
    pub user_id: &'a str,
    pub auth_method: &'a str,
    pub now: &'a str,
    pub expires_at: &'a str,
    pub user_agent: Option<&'a str>,
    pub ip: Option<&'a str>,
}

pub async fn create(pool: &Pool<Sqlite>, s: NewSession<'_>) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO sessions (id, user_id, auth_method, created_at, last_seen_at, expires_at, user_agent, ip)
         VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?6, ?7)",
    )
    .bind(s.id)
    .bind(s.user_id)
    .bind(s.auth_method)
    .bind(s.now)
    .bind(s.expires_at)
    .bind(s.user_agent)
    .bind(s.ip)
    .execute(pool)
    .await?;
    Ok(())
}

/// The user of a live session: not expired, and not disabled.
pub async fn find_user(
    pool: &Pool<Sqlite>,
    id: &str,
    now: &str,
) -> Result<Option<UserRow>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.id = ?1 AND s.expires_at > ?2 AND u.disabled = 0"
    ))
    .bind(id)
    .bind(now)
    .fetch_optional(pool)
    .await
}

/// Slides the expiry forward, but only when the session wasn't seen since `seen_before`
/// (so busy sessions don't write on every request). `true` when it was extended.
pub async fn touch(
    pool: &Pool<Sqlite>,
    id: &str,
    now: &str,
    expires_at: &str,
    seen_before: &str,
) -> Result<bool, sqlx::Error> {
    let res = sqlx::query("UPDATE sessions SET last_seen_at = ?1, expires_at = ?2 WHERE id = ?3 AND last_seen_at < ?4")
        .bind(now)
        .bind(expires_at)
        .bind(id)
        .bind(seen_before)
        .execute(pool)
        .await?;
    Ok(res.rows_affected() > 0)
}

pub async fn delete(pool: &Pool<Sqlite>, id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM sessions WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Revokes every session of a user, except `keep` (the one making the request).
pub async fn delete_for_user(
    pool: &Pool<Sqlite>,
    user_id: &str,
    keep: Option<&str>,
) -> Result<u64, sqlx::Error> {
    let res = sqlx::query("DELETE FROM sessions WHERE user_id = ?1 AND id != ?2")
        .bind(user_id)
        .bind(keep.unwrap_or(""))
        .execute(pool)
        .await?;
    Ok(res.rows_affected())
}

pub async fn delete_expired(pool: &Pool<Sqlite>, now: &str) -> Result<u64, sqlx::Error> {
    let res = sqlx::query("DELETE FROM sessions WHERE expires_at <= ?1")
        .bind(now)
        .execute(pool)
        .await?;
    Ok(res.rows_affected())
}
