//! Read-only calls to the LiMa HTTP API.

use serde_json::Value;
use std::time::Duration;

pub struct Api {
    http: reqwest::Client,
    site: String,
    token: String,
}

impl Api {
    pub fn new(url: &str, token: &str) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .user_agent(concat!("lima-mcp/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("HTTP client");
        Api {
            http,
            site: url.trim_end_matches('/').to_string(),
            token: token.to_string(),
        }
    }

    /// The address of a page in the web UI, for the model to hand to the user.
    pub fn web_url(&self, path: &str) -> String {
        format!("{}/{}", self.site, path)
    }

    /// `GET /api/<path>`. Errors are plain text meant for the model, and never contain the token.
    pub async fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value, String> {
        let url = format!("{}/api/{}", self.site, path);
        let res = self
            .http
            .get(&url)
            .bearer_auth(&self.token)
            .query(query)
            .send()
            .await
            .map_err(|e| format!("Could not reach LiMa at {}: {}", self.site, e.without_url()))?;
        let status = res.status();
        let body = res
            .text()
            .await
            .map_err(|e| format!("Could not read LiMa's answer: {}", e.without_url()))?;
        if status.is_success() {
            return serde_json::from_str(&body)
                .map_err(|e| format!("LiMa sent something unexpected: {e}"));
        }
        let error: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let code = error["error"]["code"].as_str().unwrap_or("error");
        let message = error["error"]["message"].as_str().unwrap_or("no details");
        // The server's own message already names the problem; this only says where to fix a bad token.
        let hint = if status.as_u16() == 401 {
            " Check LIMA_TOKEN."
        } else {
            ""
        };
        Err(format!("LiMa answered {status} ({code}): {message}.{hint}"))
    }
}
