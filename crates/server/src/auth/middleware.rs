//! One layer in front of the whole app: the Origin check and the sign-in requirement (a
//! session cookie or an API token).

use axum::{
    extract::{Request, State},
    http::{
        HeaderMap, HeaderValue, Method, StatusCode,
        header::{HOST, ORIGIN, SET_COOKIE},
    },
    middleware::Next,
    response::{IntoResponse, Response},
};

use super::{session, token, unauthenticated};
use crate::models::http_error::ApiErrorResponse;
use crate::state::AppState;

/// What a path needs.
enum Access {
    /// The SPA shell and its assets, `/api/health`, login and logout.
    Open,
    /// `/api/auth/me`: answers for a signed-in user, and 401 otherwise by itself.
    Optional,
    /// Everything else under `/api`, `/media`, `/docs`, `/openapi.json` and `/mcp`.
    Required,
}

fn access(path: &str) -> Access {
    match path {
        "/api/health" | "/api/auth/login" | "/api/auth/logout" => Access::Open,
        "/api/auth/me" => Access::Optional,
        _ if is_under(path, "/api")
            || is_under(path, "/media")
            || is_under(path, "/docs")
            || path == "/openapi.json"
            || path == "/mcp" =>
        {
            Access::Required
        }
        _ => Access::Open,
    }
}

fn is_under(path: &str, prefix: &str) -> bool {
    path.strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// While the password must be changed, only these work.
fn allowed_while_changing_password(path: &str) -> bool {
    matches!(
        path,
        "/api/auth/me" | "/api/auth/logout" | "/api/auth/change-password"
    )
}

pub async fn guard(State(state): State<AppState>, mut req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let access = access(&path);
    let secure = session::is_https(req.headers());
    let mut refreshed_token = None;

    // A bearer token decides who the request is; a cookie sent beside it is ignored. A
    // browser can't add an `Authorization` header to a cross-site request without a CORS
    // preflight (LiMa answers none), so a request the token authenticates needs no Origin
    // check: the browser extension sends `chrome-extension://` and `moz-extension://` origins.
    let bearer = if matches!(access, Access::Open) {
        None
    } else {
        token::from_headers(req.headers())
    };
    if let Some(bearer) = bearer {
        match token::resolve(state.db.pool(), &bearer).await {
            Ok(Some(user)) => {
                req.extensions_mut().insert(user);
            }
            Ok(None) => {
                return ApiErrorResponse::new(
                    StatusCode::UNAUTHORIZED,
                    "invalid_token",
                    "The API token is invalid, expired or revoked",
                )
                .into_response();
            }
            Err(e) => {
                tracing::error!("Could not read the API token: {e}");
                return ApiErrorResponse::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "db_failure",
                    "Database failure",
                )
                .into_response();
            }
        }
    } else {
        // The check protects a session cookie from forged writes. A request with no cookie and no
        // token has nothing to forge: it gets a plain 401 below (so an extension with no token
        // saved is told to sign in, not that its origin is wrong). Login has no cookie to
        // protect either, but a forged login would sign the victim in as someone else, so
        // the open routes keep the check.
        let anonymous =
            !matches!(access, Access::Open) && session::token_from_headers(req.headers()).is_none();
        if !anonymous && !same_origin(req.method(), req.headers()) {
            return ApiErrorResponse::new(
                StatusCode::FORBIDDEN,
                "origin_mismatch",
                "The request does not come from this site",
            )
            .into_response();
        }
        if !matches!(access, Access::Open)
            && let Some(token) = session::token_from_headers(req.headers())
        {
            match session::resolve(state.db.pool(), &token).await {
                Ok(Some(resolved)) => {
                    if resolved.refreshed {
                        refreshed_token = Some(token);
                    }
                    req.extensions_mut().insert(resolved.user);
                }
                Ok(None) => {}
                Err(e) => {
                    tracing::error!("Could not read the session: {e}");
                    return ApiErrorResponse::new(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "db_failure",
                        "Database failure",
                    )
                    .into_response();
                }
            }
        }
    }

    if matches!(access, Access::Required) {
        let media = is_under(&path, "/media");
        match req.extensions().get::<super::CurrentUser>() {
            None if media => return StatusCode::UNAUTHORIZED.into_response(),
            None => return unauthenticated().into_response(),
            Some(user) if user.must_change_password && !allowed_while_changing_password(&path) => {
                if media {
                    return StatusCode::FORBIDDEN.into_response();
                }
                return ApiErrorResponse::new(
                    StatusCode::FORBIDDEN,
                    "password_change_required",
                    "Change your password to continue",
                )
                .into_response();
            }
            Some(_) => {}
        }
    }

    let mut response = next.run(req).await;
    if let Some(token) = refreshed_token
        && let Ok(cookie) = HeaderValue::from_str(&session::set_cookie(&token, secure))
    {
        response.headers_mut().append(SET_COOKIE, cookie);
    }
    response
}

/// Requests that change something must come from this site: a browser sends `Origin` with
/// them, and it has to name the host the request was made to.
///
/// Without `Origin` (curl, scripts) the request is allowed only when it carries no session
/// cookie, or the browser says it is same-origin (`Sec-Fetch-Site`). A browser always sends
/// `Origin` on cross-site writes, so this refuses forged ones while tooling keeps working.
fn same_origin(method: &Method, headers: &HeaderMap) -> bool {
    if matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) {
        return true;
    }
    let text = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    match headers.get(ORIGIN).map(|v| v.to_str().ok()) {
        Some(Some(origin)) => {
            let origin_host = origin
                .split_once("://")
                .map(|(_, rest)| rest.split('/').next().unwrap_or(""));
            matches!((origin_host, request_host(headers)), (Some(o), Some(h)) if !o.is_empty() && o.eq_ignore_ascii_case(h))
        }
        Some(None) => false,
        None => {
            session::token_from_headers(headers).is_none()
                || matches!(text("sec-fetch-site"), Some("same-origin" | "none"))
        }
    }
}

/// The host the client asked for. Behind a proxy it may arrive as `X-Forwarded-Host`.
pub fn request_host(headers: &HeaderMap) -> Option<&str> {
    let text = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    text("x-forwarded-host")
        .and_then(|v| v.split(',').next())
        .or_else(|| text(HOST.as_str()))
        .map(str::trim)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(
                axum::http::HeaderName::from_bytes(k.as_bytes()).unwrap(),
                HeaderValue::from_str(v).unwrap(),
            );
        }
        h
    }

    #[test]
    fn paths_map_to_access() {
        for open in [
            "/",
            "/projects/abc",
            "/assets/index.js",
            "/api/health",
            "/api/auth/login",
            "/api/auth/logout",
            "/apix",
            "/mediafoo",
        ] {
            assert!(matches!(access(open), Access::Open), "{open}");
        }
        assert!(matches!(access("/api/auth/me"), Access::Optional));
        for required in [
            "/api",
            "/api/projects",
            "/api/auth/change-password",
            "/media/library/a.png",
            "/media/thumbs/x",
            "/docs",
            "/docs/",
            "/openapi.json",
        ] {
            assert!(matches!(access(required), Access::Required), "{required}");
        }
    }

    #[test]
    fn origin_rules() {
        let post = Method::POST;
        let cookie = "lima_session=abc";
        assert!(same_origin(
            &Method::GET,
            &headers(&[("origin", "https://evil.example")])
        ));
        assert!(same_origin(
            &post,
            &headers(&[
                ("origin", "http://lima.lan:6767"),
                ("host", "lima.lan:6767")
            ])
        ));
        assert!(same_origin(
            &post,
            &headers(&[
                ("origin", "https://lima.example"),
                ("host", "10.0.0.2:6767"),
                ("x-forwarded-host", "lima.example")
            ])
        ));
        assert!(!same_origin(
            &post,
            &headers(&[
                ("origin", "https://evil.example"),
                ("host", "lima.lan:6767")
            ])
        ));
        assert!(!same_origin(
            &post,
            &headers(&[("origin", "null"), ("host", "lima.lan:6767")])
        ));
        assert!(
            !same_origin(&post, &headers(&[("origin", "http://lima.lan:6767")])),
            "no host to compare"
        );
        // No Origin: fine without a session cookie, or when the browser says same-origin.
        assert!(same_origin(&post, &headers(&[])));
        assert!(!same_origin(&post, &headers(&[("cookie", cookie)])));
        assert!(same_origin(
            &post,
            &headers(&[("cookie", cookie), ("sec-fetch-site", "same-origin")])
        ));
        assert!(!same_origin(
            &post,
            &headers(&[("cookie", cookie), ("sec-fetch-site", "cross-site")])
        ));
    }
}
