//! `/mcp`: the MCP protocol over HTTP, and tools that see exactly what the token's user sees.

use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};
use serde_json::{Value, json};

use super::{
    TestApp, stl,
    tokens::{bearer, make_token},
};

async fn send(app: &TestApp, token: &str, message: Value) -> (StatusCode, Value) {
    let (status, _, body) = bearer(app, token, Method::POST, "/mcp", None, Some(message)).await;
    (status, body)
}

/// Calls a tool: `Ok` with its answer, or `Err` with the text of a failed call.
async fn call(app: &TestApp, token: &str, name: &str, arguments: Value) -> Result<Value, String> {
    let (status, answer) = send(
        app,
        token,
        json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": name, "arguments": arguments } }),
    )
    .await;
    assert_eq!((status, &answer["id"]), (StatusCode::OK, &json!(7)));
    let text = answer["result"]["content"][0]["text"].as_str().unwrap();
    if answer["result"]["isError"] == true {
        Err(text.to_string())
    } else {
        Ok(serde_json::from_str(text).unwrap())
    }
}

#[tokio::test]
async fn needs_a_valid_token() {
    let app = TestApp::new().await;
    let ping = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" });
    let (status, _) = send(&app, "lima_wrong", ping.clone()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let request = Request::post("/mcp")
        .body(Body::from(ping.to_string()))
        .unwrap();
    assert_eq!(app.anonymous(request).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn speaks_the_protocol() {
    let app = TestApp::new().await;
    let (token, _) = make_token(&app, &app.admin_cookie(), "assistant").await;

    for (asked, answered) in [("2024-11-05", "2024-11-05"), ("2030-01-01", "2025-06-18")] {
        let (_, hello) = send(
            &app,
            &token,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": asked } }),
        )
        .await;
        assert_eq!(hello["result"]["protocolVersion"], answered);
        assert!(hello["result"]["capabilities"]["tools"].is_object());
    }
    let (status, body) = send(
        &app,
        &token,
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    )
    .await;
    assert_eq!((status, body), (StatusCode::ACCEPTED, Value::Null));

    let (_, list) = send(
        &app,
        &token,
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
    )
    .await;
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 7);

    for (message, code) in [
        (
            json!({ "jsonrpc": "2.0", "id": 3, "method": "resources/list" }),
            -32601,
        ),
        (
            json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "delete_project" } }),
            -32602,
        ),
        (json!({ "id": 5 }), -32600),
    ] {
        assert_eq!(send(&app, &token, message).await.1["error"]["code"], code);
    }

    // There is no event stream to open.
    let (status, _, _) = bearer(&app, &token, Method::GET, "/mcp", None, None).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn searches_page_by_page_and_opens_a_project() {
    let app = TestApp::new().await;
    app.write("desk-hook/hook.stl", &stl());
    app.write("desk-lamp/lamp.stl", &stl());
    app.write("boat/boat.stl", &stl());
    app.sync("incremental").await;
    let hook = app.project_in("desk-hook").await;
    for folder in ["desk-hook", "desk-lamp"] {
        let id = app.project_in(folder).await;
        let (status, body) = app
            .request(
                Method::PATCH,
                &format!("/api/projects/{id}"),
                Some(json!({ "tags": ["Silk PLA"] })),
            )
            .await;
        assert!(status.is_success(), "{body}");
    }
    let (token, _) = make_token(&app, &app.admin_cookie(), "assistant").await;

    // The filter's `#`, quotes and space survive the trip to the API.
    let search = |cursor: Value| json!({ "query": "#\"silk pla\"", "sort": "name", "limit": 1, "cursor": cursor });
    let first = call(&app, &token, "search_projects", search(Value::Null))
        .await
        .unwrap();
    let project = &first["projects"][0];
    assert_eq!(first["projects"].as_array().unwrap().len(), 1);
    assert_eq!(project["id"], hook.as_str());
    assert_eq!(project["tags"], json!(["Silk PLA"]));
    assert_eq!(
        project["url"],
        format!("http://lima.lan:6767/projects/{hook}")
    );
    let second = call(
        &app,
        &token,
        "search_projects",
        search(first["next_cursor"].clone()),
    )
    .await
    .unwrap();
    assert_eq!(
        second["projects"][0]["id"],
        app.project_in("desk-lamp").await.as_str()
    );

    let detail = call(&app, &token, "get_project", json!({ "id": hook }))
        .await
        .unwrap();
    assert_eq!(detail["files_total"], 1);
    let stats = call(&app, &token, "library_stats", json!({}))
        .await
        .unwrap();
    assert_eq!(stats["projects"], 3);
}

#[tokio::test]
async fn a_tool_sees_what_the_tokens_user_sees() {
    let app = TestApp::new().await;
    let collection = app
        .post(
            "/api/collections",
            json!({ "name": "Secret", "visibility": "private" }),
        )
        .await;
    let id = &collection["id"];
    assert!(id.is_string(), "{collection}");
    let viewer = app.user_cookie("vera", "viewer").await;
    let (viewer, _) = make_token(&app, &viewer, "assistant").await;
    let (admin, _) = make_token(&app, &app.admin_cookie(), "assistant").await;

    assert!(
        call(&app, &admin, "get_collection", json!({ "id": id }))
            .await
            .is_ok()
    );
    let refused = call(&app, &viewer, "get_collection", json!({ "id": id }))
        .await
        .unwrap_err();
    assert!(refused.contains("404"), "{refused}");
    let list = call(&app, &viewer, "list_collections", json!({}))
        .await
        .unwrap();
    assert!(!list.to_string().contains("Secret"), "{list}");

    assert!(
        call(&app, &admin, "list_duplicates", json!({}))
            .await
            .is_ok()
    );
    let refused = call(&app, &viewer, "list_duplicates", json!({}))
        .await
        .unwrap_err();
    assert!(refused.contains("insufficient_role"), "{refused}");
}
