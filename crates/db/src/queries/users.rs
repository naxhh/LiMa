//! Users: identity, role and the password hash.

use sqlx::{FromRow, Pool, Sqlite};

#[derive(Debug, Clone, FromRow)]
pub struct UserRow {
    pub id: String,
    pub username: String,
    pub email: Option<String>,
    pub role: String,
    pub disabled: bool,
    pub must_change_password: bool,
    /// `None` until a password is set (the seeded admin, or users who sign in another way).
    pub password_hash: Option<String>,
}

pub(crate) const COLUMNS: &str = "u.id, u.username, u.email, u.role, u.disabled, u.must_change_password, u.password_hash";

/// Usernames are case-insensitive (the column is `COLLATE NOCASE`).
pub async fn find_by_username(pool: &Pool<Sqlite>, username: &str) -> Result<Option<UserRow>, sqlx::Error> {
    sqlx::query_as(&format!("SELECT {COLUMNS} FROM users u WHERE u.username = ?1"))
        .bind(username)
        .fetch_optional(pool)
        .await
}

pub async fn find_by_id(pool: &Pool<Sqlite>, id: &str) -> Result<Option<UserRow>, sqlx::Error> {
    sqlx::query_as(&format!("SELECT {COLUMNS} FROM users u WHERE u.id = ?1"))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// The seeded admin: no password yet, and one must be chosen on first login.
pub async fn awaiting_first_password(pool: &Pool<Sqlite>) -> Result<Vec<UserRow>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM users u WHERE u.password_hash IS NULL AND u.must_change_password = 1 ORDER BY u.created_at, u.username"
    ))
    .fetch_all(pool)
    .await
}

/// Sets the first password. Does nothing (returns `false`) when the user already has one,
/// so two racing starts can't overwrite each other.
pub async fn set_first_password(pool: &Pool<Sqlite>, id: &str, hash: &str, now: &str) -> Result<bool, sqlx::Error> {
    let res = sqlx::query(
        "UPDATE users SET password_hash = ?1, must_change_password = 1, updated_at = ?2 WHERE id = ?3 AND password_hash IS NULL",
    )
    .bind(hash)
    .bind(now)
    .bind(id)
    .execute(pool)
    .await?;
    Ok(res.rows_affected() == 1)
}

/// Replaces the password hash and sets whether the user must pick a new one at next login.
pub async fn set_password(pool: &Pool<Sqlite>, id: &str, hash: &str, must_change: bool, now: &str) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET password_hash = ?1, must_change_password = ?2, updated_at = ?3 WHERE id = ?4")
        .bind(hash)
        .bind(must_change)
        .bind(now)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}
