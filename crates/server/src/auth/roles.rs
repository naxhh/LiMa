//! Role checks. Roles are ordered: viewer < member < admin.
//!
//! `app::router` puts every route in one of three groups and wraps the group in one of these
//! layers, so a route's role is read off the group it sits in. The role is the one the
//! middleware just read from the database, so a change applies on the next request.
//!
//! A few handlers also call `CurrentUser::require` when the role depends on the request
//! (a delete is permanent when the trash is off, so it needs an admin).

use axum::{
    extract::Request,
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Response},
};

use super::{CurrentUser, Role, unauthenticated};
use crate::models::http_error::ApiErrorResponse;

pub fn insufficient_role(min: Role) -> ApiErrorResponse {
    let message = match min {
        Role::Admin => "This needs the admin role",
        Role::Member => "This needs the member role or higher",
        Role::Viewer => "This needs a signed-in user",
    };
    ApiErrorResponse::new(StatusCode::FORBIDDEN, "insufficient_role", message)
}

async fn require(min: Role, req: Request, next: Next) -> Response {
    match req.extensions().get::<CurrentUser>() {
        None => unauthenticated().into_response(),
        Some(user) if !user.role.at_least(min) => insufficient_role(min).into_response(),
        Some(_) => next.run(req).await,
    }
}

/// Members and admins.
pub async fn member(req: Request, next: Next) -> Response {
    require(Role::Member, req, next).await
}

/// Admins only.
pub async fn admin(req: Request, next: Next) -> Response {
    require(Role::Admin, req, next).await
}
