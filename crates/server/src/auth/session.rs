//! Sessions: a random token in an HttpOnly cookie; only its SHA-256 is stored.

use axum::http::{HeaderMap, header::COOKIE};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use lima_db::queries::{sessions, users::UserRow};
use password_hash::rand_core::{OsRng, RngCore};
use sha2::{Digest, Sha256};
use sqlx::{Pool, Sqlite};
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};

use super::{CurrentUser, Role};

pub const COOKIE_NAME: &str = "lima_session";
/// A session lasts this long after it was last used.
pub const LIFETIME: Duration = Duration::days(30);
/// A session is written to (last seen, new expiry) at most this often.
pub const TOUCH_EVERY: Duration = Duration::minutes(10);

/// 32 random bytes, base64url.
pub fn new_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// What is stored (and looked up) for a token.
pub fn token_id(token: &str) -> String {
    format!("{:x}", Sha256::digest(token.as_bytes()))
}

pub fn format(t: OffsetDateTime) -> String {
    t.format(&Rfc3339).unwrap()
}

pub fn expiry_from(now: OffsetDateTime) -> String {
    format(now + LIFETIME)
}

pub fn token_from_headers(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == COOKIE_NAME)
        .map(|(_, value)| value.to_string())
        .filter(|v| !v.is_empty())
}

/// Behind a TLS-terminating proxy the cookie must still be `Secure`.
pub fn is_https(headers: &HeaderMap) -> bool {
    headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("https"))
}

pub fn set_cookie(token: &str, secure: bool) -> String {
    let mut cookie = format!(
        "{COOKIE_NAME}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={}",
        LIFETIME.whole_seconds()
    );
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

pub fn clear_cookie(secure: bool) -> String {
    let mut cookie = format!("{COOKIE_NAME}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0");
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

pub fn current_user(row: UserRow, session_id: String) -> CurrentUser {
    CurrentUser {
        id: row.id,
        username: row.username,
        email: row.email,
        role: Role::from_db(&row.role),
        must_change_password: row.must_change_password,
        session_id,
        token_id: None,
    }
}

pub struct Resolved {
    pub user: CurrentUser,
    /// The expiry moved: the cookie should be sent again so the browser keeps it as long.
    pub refreshed: bool,
}

/// The user behind a cookie token, if the session is live. Slides the expiry.
pub async fn resolve(pool: &Pool<Sqlite>, token: &str) -> Result<Option<Resolved>, sqlx::Error> {
    let id = token_id(token);
    let now = OffsetDateTime::now_utc();
    let Some(row) = sessions::find_user(pool, &id, &format(now)).await? else {
        return Ok(None);
    };
    let refreshed = sessions::touch(
        pool,
        &id,
        &format(now),
        &expiry_from(now),
        &format(now - TOUCH_EVERY),
    )
    .await?;
    Ok(Some(Resolved {
        user: current_user(row, id),
        refreshed,
    }))
}
