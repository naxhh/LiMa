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

pub(crate) const COLUMNS: &str =
    "u.id, u.username, u.email, u.role, u.disabled, u.must_change_password, u.password_hash";

/// Usernames are case-insensitive (the column is `COLLATE NOCASE`).
pub async fn find_by_username(
    pool: &Pool<Sqlite>,
    username: &str,
) -> Result<Option<UserRow>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM users u WHERE u.username = ?1"
    ))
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
pub async fn set_first_password(
    pool: &Pool<Sqlite>,
    id: &str,
    hash: &str,
    now: &str,
) -> Result<bool, sqlx::Error> {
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
pub async fn set_password(
    pool: &Pool<Sqlite>,
    id: &str,
    hash: &str,
    must_change: bool,
    now: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET password_hash = ?1, must_change_password = ?2, updated_at = ?3 WHERE id = ?4")
        .bind(hash)
        .bind(must_change)
        .bind(now)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// A user as the admin list shows them.
#[derive(Debug, Clone, FromRow)]
pub struct UserSummary {
    pub id: String,
    pub username: String,
    pub email: Option<String>,
    pub role: String,
    pub disabled: bool,
    pub must_change_password: bool,
    pub created_at: String,
    /// Sessions that haven't expired.
    pub active_sessions: i64,
    /// The last time any of those was used.
    pub last_seen_at: Option<String>,
}

const SUMMARY: &str = "u.id, u.username, u.email, u.role, u.disabled, u.must_change_password, u.created_at,
    (SELECT COUNT(*) FROM sessions s WHERE s.user_id = u.id AND s.expires_at > ?1) AS active_sessions,
    (SELECT MAX(s.last_seen_at) FROM sessions s WHERE s.user_id = u.id AND s.expires_at > ?1) AS last_seen_at";

/// Every user, admins first.
pub async fn list(pool: &Pool<Sqlite>, now: &str) -> Result<Vec<UserSummary>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {SUMMARY} FROM users u
         ORDER BY CASE u.role WHEN 'admin' THEN 0 WHEN 'member' THEN 1 ELSE 2 END, u.username"
    ))
    .bind(now)
    .fetch_all(pool)
    .await
}

pub async fn summary(
    pool: &Pool<Sqlite>,
    id: &str,
    now: &str,
) -> Result<Option<UserSummary>, sqlx::Error> {
    sqlx::query_as(&format!("SELECT {SUMMARY} FROM users u WHERE u.id = ?2"))
        .bind(now)
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// Adds a user (with their Favourites collection) who must change the given password at
/// first sign in. `false` when the username is taken (usernames are case-insensitive).
pub async fn create(
    pool: &Pool<Sqlite>,
    id: &str,
    username: &str,
    role: &str,
    password_hash: &str,
    now: &str,
) -> Result<bool, sqlx::Error> {
    let res = sqlx::query(
        "INSERT INTO users (id, username, role, must_change_password, password_hash, created_at, updated_at)
         VALUES (?1, ?2, ?3, 1, ?4, ?5, ?5) ON CONFLICT(username) DO NOTHING",
    )
    .bind(id)
    .bind(username)
    .bind(role)
    .bind(password_hash)
    .bind(now)
    .execute(pool)
    .await?;
    if res.rows_affected() != 1 {
        return Ok(false);
    }
    crate::queries::collections::ensure_favourites(pool, id, now).await?;
    Ok(true)
}

/// What `set_role_and_disabled` did.
#[derive(Debug, PartialEq, Eq)]
pub enum Updated {
    Done,
    /// The change would leave no active admin.
    LastAdmin,
    NotFound,
}

/// Sets the role and whether the account is disabled, refusing a change that would leave no
/// active admin (checked in the same statement as the update, so two requests can't both
/// pass it). Disabling also signs the user out everywhere.
pub async fn set_role_and_disabled(
    pool: &Pool<Sqlite>,
    id: &str,
    role: &str,
    disabled: bool,
    now: &str,
) -> Result<Updated, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let res = sqlx::query(
        "UPDATE users SET role = ?1, disabled = ?2, updated_at = ?3
         WHERE id = ?4
           AND (?5
                OR NOT (role = 'admin' AND disabled = 0)
                OR EXISTS (SELECT 1 FROM users o WHERE o.id != ?4 AND o.role = 'admin' AND o.disabled = 0))",
    )
    .bind(role)
    .bind(disabled)
    .bind(now)
    .bind(id)
    .bind(role == "admin" && !disabled)
    .execute(&mut *tx)
    .await?;
    if res.rows_affected() == 0 {
        let exists: Option<(i64,)> = sqlx::query_as("SELECT 1 FROM users WHERE id = ?1")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
        return Ok(if exists.is_some() {
            Updated::LastAdmin
        } else {
            Updated::NotFound
        });
    }
    if disabled {
        sqlx::query("DELETE FROM sessions WHERE user_id = ?1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(Updated::Done)
}
