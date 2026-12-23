//! `POST /mcp`: a read-only MCP server, so an AI assistant can search the library.
//!
//! JSON-RPC 2.0 over MCP's streamable HTTP transport, only what a tools-only server needs: every
//! request gets one JSON answer, with no sessions and no event stream. `auth::middleware` signs
//! the caller in as on any other route, normally with an API token.

mod api;
mod tools;

use api::Api;
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use serde_json::{Value, json};

use crate::auth::CurrentUser;

/// Protocol revisions this server can speak, newest first.
const VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "Read-only access to a LiMa library of 3D models and their files. \
Start with search_projects (it has a small search language), then get_project for the files of one result. \
Share the `url` fields with the user so they can open a page in LiMa.";

type Failure = (i64, String);

/// The `/mcp` route. `api` holds the routes under `/api`, which the tools call.
pub fn router(api: Router) -> Router {
    Router::new().route("/mcp", post(handle)).with_state(api)
}

async fn handle(
    State(routes): State<Router>,
    user: CurrentUser,
    headers: HeaderMap,
    body: String,
) -> Response {
    let api = Api::new(routes, user, &headers);
    match answer(&api, &body).await {
        Some(reply) => Json(reply).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

/// Answers one message. Notifications get no answer.
async fn answer(api: &Api, body: &str) -> Option<Value> {
    let message: Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => return Some(failure(Value::Null, -32700, &format!("Parse error: {e}"))),
    };
    let Some(method) = message["method"].as_str() else {
        // Answers to requests (we send none) are ignored; anything else is malformed.
        let is_answer = message.get("result").is_some() || message.get("error").is_some();
        return (!is_answer).then(|| failure(Value::Null, -32600, "Invalid request"));
    };
    let id = message.get("id")?.clone();
    Some(match dispatch(api, method, &message["params"]).await {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, text)) => failure(id, code, &text),
    })
}

async fn dispatch(api: &Api, method: &str, params: &Value) -> Result<Value, Failure> {
    match method {
        "initialize" => Ok(initialize(params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools::definitions() })),
        "tools/call" => {
            let name = params["name"]
                .as_str()
                .ok_or((-32602, "Missing tool name".to_string()))?;
            if !tools::exists(name) {
                return Err((-32602, format!("Unknown tool: {name}")));
            }
            let args = if params["arguments"].is_object() {
                &params["arguments"]
            } else {
                &Value::Null
            };
            // A failing call is a result the model can read, not a protocol error.
            Ok(match tools::call(api, name, args).await {
                Ok(value) => {
                    json!({ "content": [{ "type": "text", "text": value.to_string() }] })
                }
                Err(text) => {
                    json!({ "content": [{ "type": "text", "text": text }], "isError": true })
                }
            })
        }
        _ => Err((-32601, format!("Method not found: {method}"))),
    }
}

fn initialize(params: &Value) -> Value {
    let asked = params["protocolVersion"].as_str().unwrap_or_default();
    let version = VERSIONS
        .iter()
        .find(|v| **v == asked)
        .unwrap_or(&VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "lima", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

fn failure(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}
