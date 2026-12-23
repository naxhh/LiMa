//! Read-only calls to the app's own API routes, in-process, as the user who is asking. The
//! routes apply that user's role and what they may see, so the tools have no rules of their own.

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{HeaderMap, Request},
};
use serde_json::Value;
use tower::ServiceExt;

use crate::auth::{CurrentUser, middleware::request_host, session::is_https};

pub struct Api {
    /// The routes under `/api`, without that prefix.
    routes: Router,
    user: CurrentUser,
    /// The address the client reached LiMa at, for links to the web UI.
    site: String,
}

impl Api {
    pub fn new(routes: Router, user: CurrentUser, headers: &HeaderMap) -> Self {
        let scheme = if is_https(headers) { "https" } else { "http" };
        let site = request_host(headers)
            .map(|host| format!("{scheme}://{host}"))
            .unwrap_or_default();
        Api { routes, user, site }
    }

    /// The address of a page in the web UI, for the model to hand to the user.
    pub fn web_url(&self, path: &str) -> String {
        format!("{}/{}", self.site, path)
    }

    /// `GET /api/<path>`. Errors are plain text meant for the model.
    pub async fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value, String> {
        let query = serde_urlencoded::to_string(query).map_err(|e| e.to_string())?;
        let request = Request::get(format!("/{path}?{query}"))
            .extension(self.user.clone())
            .body(Body::empty())
            .map_err(|e| e.to_string())?;
        let Ok(response) = self.routes.clone().oneshot(request).await;
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX)
            .await
            .map_err(|e| format!("Could not read LiMa's answer: {e}"))?;
        if status.is_success() {
            return serde_json::from_slice(&body)
                .map_err(|e| format!("LiMa sent something unexpected: {e}"));
        }
        let error: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        let code = error["error"]["code"].as_str().unwrap_or("error");
        let message = error["error"]["message"].as_str().unwrap_or("no details");
        Err(format!("LiMa answered {status} ({code}): {message}."))
    }
}
