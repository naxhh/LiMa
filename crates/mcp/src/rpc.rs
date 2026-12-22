//! The MCP side: JSON-RPC 2.0 messages, one per line. Only what a tools-only server needs.

use crate::api::Api;
use crate::tools;
use serde_json::{Value, json};

/// Protocol revisions this server can speak, newest first.
const VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "Read-only access to a LiMa library of 3D models and their files. \
Start with search_projects (it has a small search language), then get_project for the files of one result. \
Share the `url` fields with the user so they can open a page in LiMa.";

pub struct Server {
    api: Api,
}

type Failure = (i64, String);

impl Server {
    pub fn new(api: Api) -> Self {
        Server { api }
    }

    /// Answers one incoming line. Notifications get no answer.
    pub async fn handle_line(&self, line: &str) -> Option<String> {
        let message: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => return Some(failure(Value::Null, -32700, &format!("Parse error: {e}"))),
        };
        let Some(method) = message["method"].as_str() else {
            // Answers to requests (we send none) are ignored; anything else is malformed.
            let is_answer = message.get("result").is_some() || message.get("error").is_some();
            return (!is_answer).then(|| failure(Value::Null, -32600, "Invalid request"));
        };
        let id = message.get("id").cloned();
        let outcome = self.dispatch(method, &message["params"]).await;
        let id = id?;
        Some(match outcome {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string(),
            Err((code, text)) => failure(id, code, &text),
        })
    }

    async fn dispatch(&self, method: &str, params: &Value) -> Result<Value, Failure> {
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
                Ok(match tools::call(&self.api, name, args).await {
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

fn failure(id: Value, code: i64, message: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::sync::oneshot;

    /// A one-request HTTP server: answers with `status` and `body`, and reports the request it got.
    async fn mock(status: &str, body: &str) -> (String, oneshot::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (sent, got) = oneshot::channel();
        let reply = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut chunk = [0u8; 1024];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = socket.read(&mut chunk).await.unwrap();
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&chunk[..n]);
            }
            socket.write_all(reply.as_bytes()).await.unwrap();
            let _ = sent.send(String::from_utf8_lossy(&request).to_string());
        });
        (url, got)
    }

    fn server(url: &str) -> Server {
        Server::new(Api::new(url, "lima_secret"))
    }

    async fn ask(server: &Server, message: Value) -> Value {
        let line = server
            .handle_line(&message.to_string())
            .await
            .expect("an answer");
        serde_json::from_str(&line).unwrap()
    }

    fn call(name: &str, arguments: Value) -> Value {
        json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": name, "arguments": arguments } })
    }

    #[tokio::test]
    async fn initialize_answers_with_a_version_it_speaks() {
        let s = server("http://127.0.0.1:1");
        let older = ask(&s, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).await;
        assert_eq!(older["result"]["protocolVersion"], "2024-11-05");
        let newer = ask(&s, json!({ "jsonrpc": "2.0", "id": 2, "method": "initialize", "params": { "protocolVersion": "2030-01-01" } })).await;
        assert_eq!(newer["result"]["protocolVersion"], VERSIONS[0]);
        assert_eq!(newer["id"], 2);
        assert!(newer["result"]["capabilities"]["tools"].is_object());
    }

    #[tokio::test]
    async fn notifications_get_no_answer_and_bad_input_gets_an_error() {
        let s = server("http://127.0.0.1:1");
        assert!(
            s.handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
                .await
                .is_none()
        );
        assert!(
            s.handle_line(r#"{"jsonrpc":"2.0","method":"notifications/unknown"}"#)
                .await
                .is_none()
        );
        let parse = ask_line(&s, "{not json").await;
        assert_eq!(parse["error"]["code"], -32700);
        let unknown = ask(
            &s,
            json!({ "jsonrpc": "2.0", "id": 3, "method": "resources/list" }),
        )
        .await;
        assert_eq!(unknown["error"]["code"], -32601);
        assert_eq!(unknown["id"], 3);
    }

    async fn ask_line(server: &Server, line: &str) -> Value {
        serde_json::from_str(&server.handle_line(line).await.expect("an answer")).unwrap()
    }

    #[tokio::test]
    async fn lists_only_read_only_tools() {
        let s = server("http://127.0.0.1:1");
        let listed = ask(
            &s,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        )
        .await;
        let tools = listed["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 7);
        assert!(
            tools
                .iter()
                .all(|t| t["annotations"]["readOnlyHint"] == true
                    && t["inputSchema"]["type"] == "object")
        );
    }

    #[tokio::test]
    async fn an_unknown_tool_is_a_protocol_error() {
        let s = server("http://127.0.0.1:1");
        let answer = ask(&s, call("delete_project", json!({}))).await;
        assert_eq!(answer["error"]["code"], -32602);
    }

    #[tokio::test]
    async fn search_sends_the_token_and_the_filters_and_shortens_the_answer() {
        let body = json!({
            "items": [{ "id": "p1", "name": "Benchy", "description": "x".repeat(500), "tags": [{ "id": "t", "name": "PLA", "color": "#fff" }],
                        "collections": [], "model_formats": ["STL"], "asset_count": 2, "image_count": 1, "total_bytes": 10, "is_favourite": true,
                        "folder_path": "benchy", "created_by": "nacho", "updated_at": "now" }],
            "next_cursor": "abc",
        });
        let (url, request) = mock("200 OK", &body.to_string()).await;
        let answer = ask(
            &server(&url),
            call(
                "search_projects",
                json!({ "query": "#PLA in:desk", "sort": "name", "limit": 5 }),
            ),
        )
        .await;

        let request = request.await.unwrap();
        let first = request.lines().next().unwrap();
        assert!(first.starts_with("GET /api/projects?"), "{first}");
        assert!(
            first.contains("limit=5") && first.contains("sort=name"),
            "{first}"
        );
        assert!(
            first.contains("query=%23PLA+in%3Adesk") || first.contains("query=%23PLA%20in%3Adesk"),
            "{first}"
        );
        assert!(
            request
                .to_lowercase()
                .contains("authorization: bearer lima_secret")
        );

        assert_ne!(answer["result"]["isError"], true, "{answer}");
        let text = answer["result"]["content"][0]["text"].as_str().unwrap();
        let result: Value = serde_json::from_str(text).unwrap();
        let project = &result["projects"][0];
        assert_eq!(project["tags"], json!(["PLA"]));
        assert_eq!(project["formats"], json!(["STL"]));
        assert_eq!(project["files"], 2);
        assert!(project["description"].as_str().unwrap().len() < 210);
        assert_eq!(project["url"], format!("{url}/projects/p1"));
        assert!(project.get("folder_path").is_none());
        // One project on a page of five is the last page, whatever cursor LiMa sent.
        assert!(result["next_cursor"].is_null());
    }

    #[tokio::test]
    async fn a_full_page_keeps_its_cursor() {
        let body = json!({ "items": [{ "id": "p1" }, { "id": "p2" }], "next_cursor": "abc" });
        let (url, _) = mock("200 OK", &body.to_string()).await;
        let answer = ask(
            &server(&url),
            call("search_projects", json!({ "limit": 2 })),
        )
        .await;
        let result: Value =
            serde_json::from_str(answer["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(result["next_cursor"], "abc");
    }

    #[tokio::test]
    async fn api_errors_come_back_as_readable_tool_errors_without_the_token() {
        let (url, _) = mock(
            "401 Unauthorized",
            r#"{"error":{"code":"invalid_token","message":"Invalid API token"}}"#,
        )
        .await;
        let answer = ask(&server(&url), call("library_stats", json!({}))).await;
        assert_eq!(answer["result"]["isError"], true);
        let text = answer["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("401") && text.contains("invalid_token") && text.contains("LIMA_TOKEN"),
            "{text}"
        );
        assert!(!text.contains("lima_secret"));
    }

    #[tokio::test]
    async fn an_unreachable_server_is_a_tool_error() {
        let answer = ask(
            &server("http://127.0.0.1:1"),
            call("library_stats", json!({})),
        )
        .await;
        assert_eq!(answer["result"]["isError"], true);
        let text = answer["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("Could not reach LiMa") && !text.contains("lima_secret"),
            "{text}"
        );
    }

    #[tokio::test]
    async fn bad_arguments_never_reach_the_server() {
        let answer = ask(
            &server("http://127.0.0.1:1"),
            call("get_project", json!({ "id": "../users" })),
        )
        .await;
        assert_eq!(answer["result"]["isError"], true);
        assert!(
            answer["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("not a valid id")
        );
    }
}
