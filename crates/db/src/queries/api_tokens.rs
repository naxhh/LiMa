//! API tokens. `token_hash` is the hash of the token, never the token itself.

use sqlx::{FromRow, Pool, Sqlite};

use super::users::{COLUMNS, UserRow};

#[derive(Debug, Clone, FromRow)]
pub struct TokenRow {
    pub id: String,
    pub user_id: String,
    pub name: String,
    pub hint: String,
    pub created_at: String,
    pub last_used_at: Option<String>,
    pub expires_at: Option<String>,
}

pub struct NewToken<'a> {
    pub id: &'a str,
    pub user_id: &'a str,
    pub name: &'a str,
    pub token_hash: &'a str,
    pub hint: &'a str,
    pub now: &'a str,
    pub expires_at: Option<&'a str>,
}

const TOKEN_COLUMNS: &str = "id, user_id, name, hint, created_at, last_used_at, expires_at";

/// Stores a token unless the user already has `max` of them (`false`: refused). The count and
/// the insert are one statement, so two requests can't both slip past the limit.
pub async fn create(pool: &Pool<Sqlite>, t: NewToken<'_>, max: i64) -> Result<bool, sqlx::Error> {
    let res = sqlx::query(
        "INSERT INTO api_tokens (id, user_id, name, token_hash, hint, created_at, expires_at)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7
         WHERE (SELECT COUNT(*) FROM api_tokens WHERE user_id = ?2) < ?8",
    )
    .bind(t.id)
    .bind(t.user_id)
    .bind(t.name)
    .bind(t.token_hash)
    .bind(t.hint)
    .bind(t.now)
    .bind(t.expires_at)
    .bind(max)
    .execute(pool)
    .await?;
    Ok(res.rows_affected() == 1)
}

/// The user's tokens, newest first.
pub async fn list_for_user(
    pool: &Pool<Sqlite>,
    user_id: &str,
) -> Result<Vec<TokenRow>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {TOKEN_COLUMNS} FROM api_tokens WHERE user_id = ?1 ORDER BY created_at DESC, id"
    ))
    .bind(user_id)
    .fetch_all(pool)
    .await
}

pub async fn find(pool: &Pool<Sqlite>, id: &str) -> Result<Option<TokenRow>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {TOKEN_COLUMNS} FROM api_tokens WHERE id = ?1"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await
}

pub async fn delete(pool: &Pool<Sqlite>, id: &str) -> Result<bool, sqlx::Error> {
    let res = sqlx::query("DELETE FROM api_tokens WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected() > 0)
}

#[derive(Debug, Clone, FromRow)]
pub struct TokenUser {
    #[sqlx(flatten)]
    pub user: UserRow,
    pub token_id: String,
}

/// The user of a live token: not expired, and not disabled.
pub async fn find_user(
    pool: &Pool<Sqlite>,
    token_hash: &str,
    now: &str,
) -> Result<Option<TokenUser>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {COLUMNS}, t.id AS token_id FROM api_tokens t JOIN users u ON u.id = t.user_id
         WHERE t.token_hash = ?1 AND (t.expires_at IS NULL OR t.expires_at > ?2) AND u.disabled = 0"
    ))
    .bind(token_hash)
    .bind(now)
    .fetch_optional(pool)
    .await
}

/// Records a use, but only when the token wasn't used since `used_before`, so a busy
/// client doesn't write on every request.
pub async fn touch(
    pool: &Pool<Sqlite>,
    id: &str,
    now: &str,
    used_before: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE api_tokens SET last_used_at = ?1 WHERE id = ?2 AND (last_used_at IS NULL OR last_used_at < ?3)")
        .bind(now)
        .bind(id)
        .bind(used_before)
        .execute(pool)
        .await?;
    Ok(())
}
