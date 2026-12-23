//! Bambu account login for MakerWorld downloads.
//!
//! After a login the token is handed to the browser as an HttpOnly cookie scoped to `/api`,
//! and read back from that cookie when an import needs it. The server only keeps a copy for a
//! user whose collection is kept in sync (see `collection_sync`), under that user, so
//! background syncs download with their own account.

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use lima_db::queries::collection_sources as db;
use lima_importers::bambu::{self, AuthError, LoginOutcome};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::auth::CurrentUser;
use crate::collection_sync::BAMBU_TOKEN;
use crate::models::http_error::{ApiErrorBody, ApiErrorResponse};
use crate::state::AppState;

pub const COOKIE: &str = "lima_bambu_token";
/// Cookie lifetime when the token does not say when it expires.
const DEFAULT_MAX_AGE: i64 = 30 * 24 * 3600;

#[derive(Serialize, ToSchema)]
pub struct BambuStatusResponse {
    pub logged_in: bool,
    /// Token expiry (unix seconds), when the token carries one.
    pub expires_at: Option<i64>,
}

#[derive(Deserialize, ToSchema)]
pub struct BambuLoginRequest {
    /// Bambu account email.
    pub account: String,
    pub password: String,
}

#[derive(Deserialize, ToSchema)]
pub struct BambuSendCodeRequest {
    /// Bambu account email. Works for accounts created with Google/Apple sign-in too,
    /// which have no Bambu password.
    pub account: String,
}

#[derive(Deserialize, ToSchema)]
pub struct BambuCodeRequest {
    pub account: String,
    /// Code Bambu emailed.
    pub code: String,
}

#[derive(Deserialize, ToSchema)]
pub struct BambuTfaRequest {
    pub tfa_key: String,
    /// Code from the authenticator app.
    pub code: String,
}

#[derive(Deserialize, ToSchema)]
pub struct BambuTokenRequest {
    /// Access token copied from the `token` cookie of a logged-in makerworld.com session.
    pub token: String,
}

#[derive(Serialize, ToSchema)]
pub struct BambuLoginResponse {
    /// `logged_in`, `code_sent` (finish with /login/code) or `tfa_required` (finish with /login/tfa).
    pub status: String,
    pub tfa_key: Option<String>,
    pub expires_at: Option<i64>,
}

/// Header the browser extension sends the user's makerworld.com token in.
pub const TOKEN_HEADER: &str = "x-bambu-token";

/// The Bambu token of a request: the extension's header, else the login cookie.
pub fn token_from_headers(headers: &HeaderMap) -> Option<String> {
    let from_header = headers
        .get(TOKEN_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    from_header.or_else(|| token_from_cookie(headers))
}

/// The Bambu token a user's request goes by: the one it carries, else the one the server
/// keeps for them.
pub async fn request_token(state: &AppState, user_id: &str, headers: &HeaderMap) -> Option<String> {
    match token_from_headers(headers) {
        Some(t) => Some(t),
        None => stored_token(state, user_id).await,
    }
}

/// The Bambu token the server keeps for this user.
pub async fn stored_token(state: &AppState, user_id: &str) -> Option<String> {
    crate::routes::integrations::stored(state, user_id, BAMBU_TOKEN).await
}

/// Drops the stored token once Bambu has rejected it.
pub async fn forget_rejected(state: &AppState, user_id: &str, token: &str) {
    crate::routes::integrations::forget_rejected(state, user_id, BAMBU_TOKEN, token).await;
}

fn token_from_cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(k, _)| *k == COOKIE)
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn secure(headers: &HeaderMap) -> bool {
    headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("https"))
}

fn now() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp()
}

fn set_cookie(token: &str, request: &HeaderMap) -> HeaderValue {
    let max_age = bambu::token_expiry(token)
        .map(|exp| exp - now())
        .filter(|s| *s > 0)
        .unwrap_or(DEFAULT_MAX_AGE);
    let secure = if secure(request) { "; Secure" } else { "" };
    HeaderValue::from_str(&format!(
        "{COOKIE}={token}; Path=/api; HttpOnly; SameSite=Strict; Max-Age={max_age}{secure}"
    ))
    .expect("token characters were validated")
}

pub fn clear_cookie() -> HeaderValue {
    HeaderValue::from_str(&format!(
        "{COOKIE}=; Path=/api; HttpOnly; SameSite=Strict; Max-Age=0"
    ))
    .unwrap()
}

/// Tokens go into a cookie as-is, so they must be plain cookie-safe ASCII.
pub(crate) fn valid_token(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= 8192
        && token
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b';' | b',' | b'"' | b'\\'))
}

/// 401 asking the UI to log in to Bambu again, dropping the stale cookie.
pub fn login_required() -> Response {
    let mut res = ApiErrorResponse::new(
        StatusCode::UNAUTHORIZED,
        "bambu_login_required",
        "Log in to your Bambu account to download from MakerWorld.",
    )
    .into_response();
    res.headers_mut().append(header::SET_COOKIE, clear_cookie());
    res
}

fn auth_error(e: AuthError) -> ApiErrorResponse {
    match e {
        AuthError::BadCredentials => ApiErrorResponse::new(
            StatusCode::UNAUTHORIZED,
            "bambu_bad_credentials",
            "Wrong email or password.",
        ),
        AuthError::CodeIncorrect => ApiErrorResponse::new(
            StatusCode::BAD_REQUEST,
            "bambu_code_incorrect",
            "The code is incorrect.",
        ),
        AuthError::CodeExpired => ApiErrorResponse::new(
            StatusCode::BAD_REQUEST,
            "bambu_code_expired",
            "The code has expired. A new one was sent to your email.",
        ),
        AuthError::Other(e) => {
            tracing::warn!("Bambu login failed: {e}");
            ApiErrorResponse::new(
                StatusCode::BAD_GATEWAY,
                "bambu_upstream",
                "Bambu login failed.",
            )
            .with_cause(&e.to_string())
        }
    }
}

fn logged_in(token: String, request: &HeaderMap) -> Result<Response, ApiErrorResponse> {
    if !valid_token(&token) {
        return Err(ApiErrorResponse::new(
            StatusCode::BAD_GATEWAY,
            "bambu_upstream",
            "Bambu returned an unusable token.",
        ));
    }
    let body = BambuLoginResponse {
        status: "logged_in".into(),
        tfa_key: None,
        expires_at: bambu::token_expiry(&token),
    };
    let mut res = (StatusCode::OK, Json(body)).into_response();
    res.headers_mut()
        .append(header::SET_COOKIE, set_cookie(&token, request));
    Ok(res)
}

#[utoipa::path(
    get,
    path = "/api/integrations/bambu/status",
    responses(
        (status = 200, description = "Whether your MakerWorld imports have a working Bambu token: this browser's, else the one kept for you", body = BambuStatusResponse),
    )
)]
pub async fn bambu_status(
    State(state): State<AppState>,
    user: CurrentUser,
    headers: HeaderMap,
) -> Response {
    let logins = [
        token_from_headers(&headers),
        stored_token(&state, &user.id).await,
    ];
    let (working, rejected) = first_working(logins.into_iter().flatten(), |token| {
        let http = state.http.clone();
        async move { bambu::verify_token(&http, &token).await }
    })
    .await;
    for token in &rejected {
        forget_rejected(&state, &user.id, token).await;
    }
    let mut res = Json(BambuStatusResponse {
        logged_in: working.is_some(),
        expires_at: working.as_deref().and_then(bambu::token_expiry),
    })
    .into_response();
    // Imports try this browser's login first, so a rejected one must not hide a stored one.
    if !rejected.is_empty() {
        res.headers_mut().append(header::SET_COOKIE, clear_cookie());
    }
    res
}

/// The first of `tokens` Bambu accepts, and the ones it rejected before it. One that can't be
/// checked (Bambu unreachable) counts as working: the download itself will tell.
async fn first_working<F: Future<Output = lima_importers::Result<bool>>>(
    tokens: impl Iterator<Item = String>,
    verify: impl Fn(String) -> F,
) -> (Option<String>, Vec<String>) {
    let mut rejected = vec![];
    for token in tokens {
        match verify(token.clone()).await {
            Ok(false) => rejected.push(token),
            Ok(true) => return (Some(token), rejected),
            Err(e) => {
                tracing::warn!("Could not check Bambu token: {e}");
                return (Some(token), rejected);
            }
        }
    }
    (None, rejected)
}

#[utoipa::path(
    post,
    path = "/api/integrations/bambu/login",
    request_body = BambuLoginRequest,
    responses(
        (status = 200, description = "Logged in, or a code is needed to finish", body = BambuLoginResponse),
        (status = 401, description = "Wrong email or password", body = ApiErrorBody),
        (status = 502, description = "Bambu answered unexpectedly", body = ApiErrorBody),
    )
)]
pub async fn bambu_login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<BambuLoginRequest>,
) -> Result<Response, ApiErrorResponse> {
    let account = body.account.trim();
    if account.is_empty() || body.password.is_empty() {
        return Err(ApiErrorResponse::new(
            StatusCode::BAD_REQUEST,
            "missing_fields",
            "Email and password are required.",
        ));
    }
    match bambu::login(&state.http, account, &body.password)
        .await
        .map_err(auth_error)?
    {
        LoginOutcome::Token(token) => logged_in(token, &headers),
        LoginOutcome::CodeSent => Ok(Json(BambuLoginResponse {
            status: "code_sent".into(),
            tfa_key: None,
            expires_at: None,
        })
        .into_response()),
        LoginOutcome::TfaRequired { tfa_key } => Ok(Json(BambuLoginResponse {
            status: "tfa_required".into(),
            tfa_key: Some(tfa_key),
            expires_at: None,
        })
        .into_response()),
    }
}

#[utoipa::path(
    post,
    path = "/api/integrations/bambu/login/send-code",
    request_body = BambuSendCodeRequest,
    responses(
        (status = 200, description = "Code emailed; finish with /login/code", body = BambuLoginResponse),
        (status = 400, description = "Missing email", body = ApiErrorBody),
        (status = 502, description = "Bambu answered unexpectedly", body = ApiErrorBody),
    )
)]
pub async fn bambu_send_code(
    State(state): State<AppState>,
    Json(body): Json<BambuSendCodeRequest>,
) -> Result<Response, ApiErrorResponse> {
    let account = body.account.trim();
    if account.is_empty() {
        return Err(ApiErrorResponse::new(
            StatusCode::BAD_REQUEST,
            "missing_fields",
            "Email is required.",
        ));
    }
    bambu::send_email_code(&state.http, account)
        .await
        .map_err(auth_error)?;
    Ok(Json(BambuLoginResponse {
        status: "code_sent".into(),
        tfa_key: None,
        expires_at: None,
    })
    .into_response())
}

#[utoipa::path(
    post,
    path = "/api/integrations/bambu/login/code",
    request_body = BambuCodeRequest,
    responses(
        (status = 200, description = "Logged in", body = BambuLoginResponse),
        (status = 400, description = "Code incorrect or expired", body = ApiErrorBody),
        (status = 502, description = "Bambu answered unexpectedly", body = ApiErrorBody),
    )
)]
pub async fn bambu_login_code(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<BambuCodeRequest>,
) -> Result<Response, ApiErrorResponse> {
    let token = bambu::login_with_code(&state.http, body.account.trim(), &body.code)
        .await
        .map_err(auth_error)?;
    logged_in(token, &headers)
}

#[utoipa::path(
    post,
    path = "/api/integrations/bambu/login/tfa",
    request_body = BambuTfaRequest,
    responses(
        (status = 200, description = "Logged in", body = BambuLoginResponse),
        (status = 400, description = "Code incorrect", body = ApiErrorBody),
        (status = 502, description = "Bambu answered unexpectedly", body = ApiErrorBody),
    )
)]
pub async fn bambu_login_tfa(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<BambuTfaRequest>,
) -> Result<Response, ApiErrorResponse> {
    let token = bambu::login_with_tfa(&state.http, &body.tfa_key, &body.code)
        .await
        .map_err(auth_error)?;
    logged_in(token, &headers)
}

#[utoipa::path(
    post,
    path = "/api/integrations/bambu/token",
    request_body = BambuTokenRequest,
    responses(
        (status = 200, description = "Token accepted", body = BambuLoginResponse),
        (status = 400, description = "Malformed token", body = ApiErrorBody),
        (status = 401, description = "Bambu rejected the token", body = ApiErrorBody),
    )
)]
pub async fn bambu_set_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<BambuTokenRequest>,
) -> Result<Response, ApiErrorResponse> {
    let token = body
        .token
        .trim()
        .trim_start_matches("Bearer ")
        .trim()
        .to_string();
    if !valid_token(&token) {
        return Err(ApiErrorResponse::new(
            StatusCode::BAD_REQUEST,
            "invalid_token",
            "That does not look like a token.",
        ));
    }
    match bambu::verify_token(&state.http, &token).await {
        Ok(true) => logged_in(token, &headers),
        Ok(false) => Err(ApiErrorResponse::new(
            StatusCode::UNAUTHORIZED,
            "bambu_token_rejected",
            "Bambu rejected this token.",
        )),
        Err(e) => Err(ApiErrorResponse::new(
            StatusCode::BAD_GATEWAY,
            "bambu_upstream",
            "Could not check the token with Bambu.",
        )
        .with_cause(&e.to_string())),
    }
}

#[utoipa::path(
    post,
    path = "/api/integrations/bambu/logout",
    responses((status = 204, description = "Cookie removed")),
)]
pub async fn bambu_logout(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Response, ApiErrorResponse> {
    db::delete_token(state.db.pool(), &user.id, BAMBU_TOKEN)
        .await
        .map_err(|e| {
            ApiErrorResponse::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "db_failure",
                "Database failure",
            )
            .with_cause(&e.to_string())
        })?;
    let mut res = StatusCode::NO_CONTENT.into_response();
    res.headers_mut().append(header::SET_COOKIE, clear_cookie());
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.append(
                axum::http::HeaderName::from_bytes(k.as_bytes()).unwrap(),
                HeaderValue::from_str(v).unwrap(),
            );
        }
        h
    }

    #[test]
    fn token_comes_from_the_cookie() {
        let h = headers(&[("cookie", "a=1; lima_bambu_token=abc; b=2")]);
        assert_eq!(token_from_headers(&h).as_deref(), Some("abc"));
    }

    #[test]
    fn token_comes_from_the_extension_header() {
        let h = headers(&[("x-bambu-token", " xyz ")]);
        assert_eq!(token_from_headers(&h).as_deref(), Some("xyz"));
    }

    #[test]
    fn the_header_wins_over_the_cookie() {
        let h = headers(&[
            ("x-bambu-token", "from-header"),
            ("cookie", "lima_bambu_token=from-cookie"),
        ]);
        assert_eq!(token_from_headers(&h).as_deref(), Some("from-header"));
    }

    #[test]
    fn an_empty_header_falls_back_to_the_cookie() {
        let h = headers(&[
            ("x-bambu-token", "  "),
            ("cookie", "lima_bambu_token=from-cookie"),
        ]);
        assert_eq!(token_from_headers(&h).as_deref(), Some("from-cookie"));
        assert_eq!(token_from_headers(&HeaderMap::new()), None);
    }

    #[test]
    fn reads_token_cookie() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            HeaderValue::from_static("theme=dark; lima_bambu_token=abc.def.ghi; x=1"),
        );
        assert_eq!(token_from_headers(&headers).as_deref(), Some("abc.def.ghi"));
        headers.insert(
            header::COOKIE,
            HeaderValue::from_static("lima_bambu_token="),
        );
        assert_eq!(token_from_headers(&headers), None);
    }

    #[test]
    fn cookie_flags() {
        let mut headers = HeaderMap::new();
        let plain = set_cookie("tok", &headers);
        let plain = plain.to_str().unwrap();
        assert!(
            plain.starts_with(
                "lima_bambu_token=tok; Path=/api; HttpOnly; SameSite=Strict; Max-Age=2592000"
            ),
            "{plain}"
        );
        assert!(!plain.contains("Secure"));
        headers.insert("x-forwarded-proto", HeaderValue::from_static("https"));
        assert!(
            set_cookie("tok", &headers)
                .to_str()
                .unwrap()
                .ends_with("; Secure")
        );
    }

    #[test]
    fn token_validation() {
        assert!(valid_token("eyJ.abc-_.x"));
        assert!(!valid_token("a b"));
        assert!(!valid_token("a;b"));
        assert!(!valid_token(""));
    }

    #[tokio::test]
    async fn a_rejected_login_does_not_hide_the_next_one() {
        let check = async |tokens: &[&str]| {
            let tokens = tokens.iter().map(|t| t.to_string());
            first_working(tokens, |t| async move {
                match t.as_str() {
                    "offline" => Err(lima_importers::ImportError::Upstream {
                        site: "bambu",
                        message: "down".into(),
                    }),
                    t => Ok(t.starts_with("good")),
                }
            })
            .await
        };
        let some = |t: &str| Some(t.to_string());
        assert_eq!(check(&["good", "good2"]).await, (some("good"), vec![]));
        assert_eq!(
            check(&["stale", "good"]).await,
            (some("good"), vec!["stale".to_string()])
        );
        assert_eq!(check(&["offline", "good"]).await, (some("offline"), vec![]));
        assert_eq!(check(&["stale"]).await, (None, vec!["stale".to_string()]));
        assert_eq!(check(&[]).await, (None, vec![]));
    }
}
