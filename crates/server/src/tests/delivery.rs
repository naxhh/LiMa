//! How responses are sent: compression and cache headers.

use axum::{
    body::Body,
    http::{HeaderMap, Request, StatusCode, header},
};
use serde_json::json;

use super::{TestApp, zip};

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

/// What a member uploads is served from the app's own origin, so it must never render there.
fn assert_sandboxed(headers: &HeaderMap, what: &str) {
    assert_eq!(headers["x-content-type-options"], "nosniff", "{what}");
    assert_eq!(
        headers["content-security-policy"], "sandbox; default-src 'none'",
        "{what}"
    );
}

fn is_download(headers: &HeaderMap) -> bool {
    headers
        .get("content-disposition")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("attachment"))
}

#[tokio::test]
async fn library_files_that_could_run_script_are_downloads() {
    let app = TestApp::new().await;
    let member = app.user_cookie("mia", "member").await;
    for name in [
        "evil.html",
        "evil.htm",
        "evil.svg",
        "evil.xml",
        "evil.xhtml",
        "evil.js",
        "evil.unknown",
        "model.stl",
    ] {
        app.write(&format!("lamp/{name}"), b"<script>alert(1)</script>");
    }
    for (name, mime) in [
        ("a.png", "image/png"),
        ("b.jpg", "image/jpeg"),
        ("c.webp", "image/webp"),
    ] {
        app.write(&format!("lamp/{name}"), b"image bytes");
        let uri = format!("/media/library/lamp/{name}");
        let (status, headers, _) = app
            .send_response(
                Request::get(&uri)
                    .header("cookie", &member)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert_eq!(headers["content-type"], mime, "{uri}");
        assert!(
            !headers.contains_key("content-disposition"),
            "{uri} stays inline"
        );
        assert_sandboxed(&headers, &uri);
    }
    for name in [
        "evil.html",
        "evil.htm",
        "evil.svg",
        "evil.xml",
        "evil.xhtml",
        "evil.js",
        "evil.unknown",
        "model.stl",
    ] {
        let uri = format!("/media/library/lamp/{name}");
        let (status, headers, _) = app
            .send_response(
                Request::get(&uri)
                    .header("cookie", &member)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert!(is_download(&headers), "{uri}: {headers:?}");
        assert_sandboxed(&headers, &uri);
    }
}

#[tokio::test]
async fn thumbnails_are_sandboxed_images() {
    let app = TestApp::new().await;
    let dir = app.state.paths.thumbnails().join("p");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.jpg"), b"jpeg bytes").unwrap();
    let (status, headers, _) = get(&app, "/media/thumbs/p/a.jpg", &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "image/jpeg");
    assert!(!headers.contains_key("content-disposition"));
    assert_sandboxed(&headers, "thumbnail");
}

#[tokio::test]
async fn zip_entries_that_could_run_script_are_downloads() {
    let app = TestApp::new().await;
    app.write(
        "pack/pack.zip",
        &zip(&[
            ("evil.html", b"<script>alert(1)</script>"),
            ("evil.svg", b"<svg onload=alert(1)/>"),
            ("part.stl", b"solid"),
            ("pic.png", b"image bytes"),
        ]),
    );
    app.sync("incremental").await;
    let project = app.project_in("pack").await;
    let detail = app.get(&format!("/api/projects/{project}")).await;
    let asset = detail["assets"][0]["id"].as_str().unwrap().to_string();

    for path in ["evil.html", "evil.svg", "part.stl"] {
        for download in ["", "&download=true"] {
            let uri =
                format!("/api/projects/{project}/assets/{asset}/zip/entry?path={path}{download}");
            let (status, headers, _) = get(&app, &uri, &[]).await;
            assert_eq!(status, StatusCode::OK, "{uri}");
            assert!(is_download(&headers), "{uri}: {headers:?}");
            assert!(
                headers["content-disposition"]
                    .to_str()
                    .unwrap()
                    .contains(path),
                "{uri}"
            );
            assert_sandboxed(&headers, &uri);
        }
    }

    let uri = format!("/api/projects/{project}/assets/{asset}/zip/entry?path=pic.png");
    let (status, headers, _) = get(&app, &uri, &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "image/png");
    assert!(
        !headers.contains_key("content-disposition"),
        "an image stays inline"
    );
    assert_sandboxed(&headers, "zip image");
}

#[tokio::test]
async fn every_response_has_the_basic_security_headers() {
    let app = app_with_ui().await;
    for uri in ["/", "/api/health", "/api/tags", "/assets/index-abc123.js"] {
        let (_, headers, _) = get(&app, uri, &[]).await;
        assert_eq!(headers["x-content-type-options"], "nosniff", "{uri}");
        assert_eq!(headers["x-frame-options"], "DENY", "{uri}");
        assert_eq!(headers["referrer-policy"], "no-referrer", "{uri}");
    }
    // Also an error and an unauthenticated response.
    let (status, headers, _) = app
        .anonymous(Request::get("/api/tags").body(Body::empty()).unwrap())
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(headers["x-frame-options"], "DENY");
}
