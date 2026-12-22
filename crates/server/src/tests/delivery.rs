//! How responses are sent: compression and cache headers.

use axum::{
    body::Body,
    http::{HeaderMap, Request, StatusCode, header},
};
use serde_json::json;

use super::TestApp;

/// GET like a browser: accepts gzip, plus the given extra headers.
async fn get(app: &TestApp, uri: &str, extra: &[(&str, &str)]) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut req = Request::get(uri).header(header::ACCEPT_ENCODING, "gzip, deflate, br");
    for (name, value) in extra {
        req = req.header(*name, *value);
    }
    app.send_response(req.body(Body::empty()).unwrap()).await
}

/// An app with a built UI: a shell and one hashed script.
async fn app_with_ui() -> TestApp {
    let app = TestApp::new().await;
    let ui = &app.state.paths.ui;
    std::fs::create_dir_all(ui.join("assets")).unwrap();
    std::fs::write(ui.join("index.html"), "<!doctype html>".repeat(200)).unwrap();
    std::fs::write(
        ui.join("assets/index-abc123.js"),
        "console.log(1);".repeat(200),
    )
    .unwrap();
    app
}

#[tokio::test]
async fn hashed_ui_files_are_compressed_and_immutable() {
    let app = app_with_ui().await;

    let (status, headers, body) = get(&app, "/assets/index-abc123.js", &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-encoding"], "gzip");
    assert_eq!(headers["vary"], "accept-encoding");
    assert_eq!(
        headers["cache-control"],
        "public, max-age=31536000, immutable"
    );
    assert!(body.len() < 3000, "{} bytes", body.len());

    let req = Request::get("/assets/index-abc123.js")
        .body(Body::empty())
        .unwrap();
    let (_, headers, body) = app.send_response(req).await;
    assert!(
        !headers.contains_key("content-encoding"),
        "only for clients that accept it"
    );
    assert_eq!(body.len(), 3000);
}

#[tokio::test]
async fn the_ui_shell_is_never_immutable() {
    let app = app_with_ui().await;

    // A missing asset falls back to the shell with a 200.
    for uri in ["/", "/projects/1", "/assets/index-gone.js"] {
        let (status, headers, _) = get(&app, uri, &[]).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert_eq!(headers["cache-control"], "no-cache", "{uri}");
        assert_eq!(headers["content-encoding"], "gzip", "{uri}");
    }

    // Revalidating that shell answers 304 without a content type.
    let (_, headers, _) = get(&app, "/assets/index-gone.js", &[]).await;
    let modified = headers["last-modified"].to_str().unwrap();
    let (status, headers, _) = get(
        &app,
        "/assets/index-gone.js",
        &[("if-modified-since", modified)],
    )
    .await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(!headers.contains_key("cache-control"), "{headers:?}");
}

#[tokio::test]
async fn library_files_and_downloads_are_sent_as_they_are() {
    let app = app_with_ui().await;
    app.write("lamp/notes.json", "[1]".repeat(1000).as_bytes());

    let (status, headers, body) = get(&app, "/media/library/lamp/notes.json", &[]).await;
    assert_eq!((status, body.len()), (StatusCode::OK, 3000));
    assert!(!headers.contains_key("content-encoding"));
    assert_eq!(headers["content-length"], "3000");
    assert_eq!(headers["accept-ranges"], "bytes");

    let (status, headers, body) = get(
        &app,
        "/media/library/lamp/notes.json",
        &[("range", "bytes=3-8")],
    )
    .await;
    assert_eq!(
        (status, body.as_slice()),
        (StatusCode::PARTIAL_CONTENT, b"[1][1]".as_slice())
    );
    assert_eq!(headers["content-range"], "bytes 3-8/3000");
    assert_eq!(headers["content-length"], "6");

    // JSON is compressed, unless it is a file to save.
    for i in 0..20 {
        app.post(
            "/api/tags",
            json!({ "name": format!("a tag with a long name {i}") }),
        )
        .await;
    }
    let (_, headers, _) = get(&app, "/api/tags", &[]).await;
    assert_eq!(headers["content-encoding"], "gzip");
    let (_, headers, body) = get(&app, "/api/metadata/export", &[]).await;
    assert!(
        body.len() > 1024 && !headers.contains_key("content-encoding"),
        "{headers:?}"
    );
}
