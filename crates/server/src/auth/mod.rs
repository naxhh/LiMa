//! Accounts and sessions: who is making a request.
//!
//! Handlers only see [`CurrentUser`]; how the user signed in (a password today) stays in
//! `routes::auth` and the `sessions.auth_method` column, so other providers can sit beside it.

pub mod bootstrap;
pub mod middleware;
pub mod password;
pub mod roles;
pub mod session;
pub mod throttle;
pub mod token;

use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{StatusCode, request::Parts},
};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use utoipa::ToSchema;

use crate::models::http_error::ApiErrorResponse;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Admin,
    Member,
    Viewer,
}

impl Role {
    /// Roles come from the database. The column is constrained, so anything else is
    /// treated as the least privileged one.
    pub fn from_db(role: &str) -> Self {
        match role {
            "admin" => Self::Admin,
            "member" => Self::Member,
            _ => Self::Viewer,
        }
    }

    /// Viewer < member < admin.
    fn rank(self) -> u8 {
        match self {
            Self::Viewer => 0,
            Self::Member => 1,
            Self::Admin => 2,
        }
    }

    pub fn at_least(self, min: Role) -> bool {
        self.rank() >= min.rank()
    }

    /// The value stored in `users.role`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Member => "member",
            Self::Viewer => "viewer",
        }
    }
}

/// The signed-in user of a request. Read from the database row of the session, so a role
/// change or a disabled account applies on the next request.
#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub id: String,
    pub username: String,
    pub email: Option<String>,
    pub role: Role,
    pub must_change_password: bool,
    /// The session making this request (the hash of its cookie token); empty for an API token.
    pub session_id: String,
    /// The API token making this request, when it signed in with one.
    pub token_id: Option<String>,
}

impl CurrentUser {
    /// For checks that depend on the request itself (the route groups in `roles` cover the
    /// rest): 403 `insufficient_role` unless the user has at least `min`.
    pub fn require(&self, min: Role) -> Result<(), ApiErrorResponse> {
        if self.role.at_least(min) {
            Ok(())
        } else {
            Err(roles::insufficient_role(min))
        }
    }

    /// Tokens manage the account's credentials only from a browser session: a leaked token
    /// can't mint new ones. 403 `session_required` for a request made with a token.
    pub fn require_session(&self) -> Result<(), ApiErrorResponse> {
        if self.token_id.is_none() {
            Ok(())
        } else {
            Err(ApiErrorResponse::new(
                StatusCode::FORBIDDEN,
                "session_required",
                "Sign in to LiMa in the browser to manage API tokens",
            ))
        }
    }

    /// Background jobs belong to the user who started them; admins see all. A job with no
    /// owner (a scheduled sync) is for admins only.
    /// Who is asking, for the queries that only show the collections this user may see.
    pub fn viewer(&self) -> lima_db::queries::collections::Viewer {
        lima_db::queries::collections::Viewer {
            id: self.id.clone(),
            admin: self.role == Role::Admin,
        }
    }

    pub fn owns_job(&self, owner: Option<&str>) -> bool {
        self.role == Role::Admin || owner == Some(self.id.as_str())
    }
}

pub fn unauthenticated() -> ApiErrorResponse {
    ApiErrorResponse::new(
        StatusCode::UNAUTHORIZED,
        "unauthenticated",
        "Sign in to continue",
    )
}

/// Set by the auth middleware; a route behind it always has one.
impl<S: Send + Sync> FromRequestParts<S> for CurrentUser {
    type Rejection = ApiErrorResponse;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<CurrentUser>()
            .cloned()
            .ok_or_else(unauthenticated)
    }
}

/// Where a request comes from, for login throttling: the address the closest proxy saw
/// (the last `X-Forwarded-For` entry), else the socket peer.
pub struct ClientIp(pub String);

impl<S: Send + Sync> FromRequestParts<S> for ClientIp {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let forwarded = parts
            .headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit(',').next())
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());
        let ip = forwarded
            .or_else(|| {
                parts
                    .extensions
                    .get::<ConnectInfo<SocketAddr>>()
                    .map(|c| c.0.ip().to_string())
            })
            .unwrap_or_else(|| "unknown".to_string());
        Ok(ClientIp(ip))
    }
}

/// Auth state shared by the handlers.
#[derive(Clone)]
pub struct AuthState {
    pub throttle: std::sync::Arc<throttle::LoginThrottle>,
    /// Verified against when the username is unknown, so the response time doesn't tell.
    pub dummy_hash: std::sync::Arc<str>,
}

impl AuthState {
    pub fn new() -> Self {
        let dummy = password::hash(&password::generate()).expect("hashing works");
        Self {
            throttle: Default::default(),
            dummy_hash: dummy.into(),
        }
    }
}
