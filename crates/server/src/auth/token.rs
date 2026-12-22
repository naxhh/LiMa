//! API tokens: `Authorization: Bearer lima_...`. Only the SHA-256 is stored.
//!
//! A token acts as its user with that user's role (read from the database on every request,
//! so a role change, a disabled account, an expiry or a revoke applies at once).

use axum::http::{HeaderMap, header::AUTHORIZATION};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use lima_db::queries::api_tokens;
use password_hash::rand_core::{OsRng, RngCore};
use sqlx::{Pool, Sqlite};
use time::{Duration, OffsetDateTime};

use super::{CurrentUser, session};

pub const PREFIX: &str = "lima_";
/// How many leading characters of a token the list shows (the prefix and three more).
const HINT_LEN: usize = PREFIX.len() + 3;
/// A token's last use is written at most this often.
pub const TOUCH_EVERY: Duration = Duration::minutes(10);
/// Most tokens one user may have.
pub const MAX_PER_USER: i64 = 25;

/// `lima_` and 32 random bytes, base64url.
pub fn generate() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(bytes))
}

/// What is stored (and looked up) for a token.
pub fn hash(token: &str) -> String {
    session::token_id(token)
}

pub fn hint(token: &str) -> String {
    token.chars().take(HINT_LEN).collect()
}

/// The token of an `Authorization: Bearer` header. `Some("")` for an empty one, so it is
/// refused instead of falling back to a cookie; other schemes are not ours.
pub fn from_headers(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ').unwrap_or((value, ""));
    scheme
        .eq_ignore_ascii_case("bearer")
        .then(|| token.trim().to_string())
}

/// The user behind a token, if it is live.
pub async fn resolve(pool: &Pool<Sqlite>, token: &str) -> Result<Option<CurrentUser>, sqlx::Error> {
    if !token.starts_with(PREFIX) {
        return Ok(None);
    }
    let now = OffsetDateTime::now_utc();
    let Some(found) = api_tokens::find_user(pool, &hash(token), &session::format(now)).await?
    else {
        return Ok(None);
    };
    api_tokens::touch(
        pool,
        &found.token_id,
        &session::format(now),
        &session::format(now - TOUCH_EVERY),
    )
    .await?;
    let mut user = session::current_user(found.user, String::new());
    user.token_id = Some(found.token_id);
    Ok(Some(user))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(value: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(AUTHORIZATION, value.parse().unwrap());
        h
    }

    #[test]
    fn tokens_are_random_and_recognisable() {
        let (a, b) = (generate(), generate());
        assert_ne!(a, b);
        assert!(a.starts_with("lima_") && a.len() > 40);
        assert_eq!(hint(&a).len(), HINT_LEN);
        assert_ne!(hash(&a), a);
    }

    #[test]
    fn reads_the_bearer_scheme_only() {
        assert_eq!(
            from_headers(&headers("Bearer lima_abc")).as_deref(),
            Some("lima_abc")
        );
        assert_eq!(
            from_headers(&headers("bearer   lima_abc ")).as_deref(),
            Some("lima_abc")
        );
        assert_eq!(from_headers(&headers("Bearer")).as_deref(), Some(""));
        assert_eq!(from_headers(&headers("Basic dXNlcjpwdw==")), None);
        assert_eq!(from_headers(&HeaderMap::new()), None);
    }
}
