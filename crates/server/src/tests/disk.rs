//! Writes that would fill a disk are refused (`LIMA_MIN_FREE_BYTES`).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use lima_domain::disk::DiskGuard;
use serde_json::{Value, json};

use super::{TestApp, tus};
use crate::routes::imports::{ModelImportError, import_model_now};

/// An app that keeps 1000 bytes free, and its free space, to change as the test goes.
async fn app(free: u64) -> (TestApp, Arc<AtomicU64>) {
    let free = Arc::new(AtomicU64::new(free));
    let disk = free.clone();
    let guard = DiskGuard::with_free_space(1000, move |_| Some(disk.load(Ordering::SeqCst)));
    (TestApp::with_disk(guard).await, free)
}

/// `POST /api/uploads` for a file of `length` bytes: the status and the error.
async fn try_create(app: &TestApp, bundle_id: &str, length: usize) -> (StatusCode, Value) {
    let req = Request::post("/api/uploads")
        .header("tus-resumable", "1.0.0")
        .header("upload-length", length)
        .header("upload-metadata", tus::metadata(bundle_id, "a.stl", 0))
        .body(Body::empty())
        .unwrap();
    let (status, body) = app.send(req).await;
    (status, body["error"].clone())
}

#[tokio::test]
async fn an_upload_that_does_not_fit_is_refused() {
    let (app, _) = app(1500).await;
    let bundle = tus::new_bundle(&app).await;
    let (status, error) = try_create(&app, &bundle, 501).await;
    assert_eq!(status, StatusCode::INSUFFICIENT_STORAGE);
    assert_eq!(error["code"], "insufficient_storage");
    assert_eq!(
        error["details"],
        json!({ "needed_bytes": 501, "available_bytes": 500 })
    );
    assert_eq!(
        try_create(&app, &bundle, 500).await.0,
        StatusCode::CREATED,
        "exactly what is available fits"
    );
}

#[tokio::test]
async fn an_upload_stops_when_the_space_goes_and_resumes_when_it_is_back() {
    let (app, free) = app(1500).await;
    let bundle = tus::new_bundle(&app).await;
    // Two that fit one by one, but not together.
    let first = tus::create_upload(&app, &bundle, "first.stl", 400, 0).await;
    let second = tus::create_upload(&app, &bundle, "second.stl", 400, 0).await;
    assert_eq!(
        tus::patch(&app, &second, 0, &[1; 100]).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        tus::patch(&app, &first, 0, &[1; 400]).await.0,
        StatusCode::NO_CONTENT
    );
    free.store(1000, Ordering::SeqCst);

    let (status, _) = tus::patch(&app, &second, 100, &[1; 300]).await;
    assert_eq!(status, StatusCode::INSUFFICIENT_STORAGE);
    let (_, headers) = tus::head(&app, &second).await;
    assert_eq!(headers["upload-offset"], "100", "what was stored stays");

    free.store(1500, Ordering::SeqCst);
    let (status, _) = tus::patch(&app, &second, 100, &[1; 300]).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn one_long_request_stops_midway() {
    const MIB: usize = 1024 * 1024;
    // Room for the whole file when the request starts, none after that.
    let looks = AtomicU64::new(0);
    let guard = DiskGuard::with_free_space(1000, move |_| {
        // The upload's creation, the start of the PATCH, its first bytes.
        let roomy = looks.fetch_add(1, Ordering::SeqCst) < 3;
        Some(if roomy { u64::MAX } else { 0 })
    });
    let app = TestApp::with_disk(guard).await;
    let bundle = tus::new_bundle(&app).await;
    let url = tus::create_upload(&app, &bundle, "big.stl", 40 * MIB, 0).await;

    let chunks = (0..40).map(|_| Ok::<_, std::io::Error>(vec![0u8; MIB]));
    let req = Request::patch(&url)
        .header("tus-resumable", "1.0.0")
        .header("upload-offset", 0)
        .header(header::CONTENT_TYPE, "application/offset+octet-stream")
        .body(Body::from_stream(futures_util::stream::iter(chunks)))
        .unwrap();
    let (status, body) = app.send(req).await;
    assert_eq!(status, StatusCode::INSUFFICIENT_STORAGE);
    assert_eq!(body["error"]["details"]["needed_bytes"], 24 * MIB);
    let (_, headers) = tus::head(&app, &url).await;
    assert_eq!(headers["upload-offset"], (16 * MIB).to_string());
}

#[tokio::test]
async fn a_zip_that_does_not_fit_leaves_the_bundle_as_it_was() {
    let (app, free) = app(u64::MAX).await;
    let pack = super::zip(&[("a.txt", &[b'a'; 400]), ("b.txt", &[b'b'; 400])]);
    let bundle = app.upload(&[("pack.zip", &pack)]).await;
    let id = app.project("Pack").await;
    let import = json!({ "bundle_id": bundle, "extract_zips": true });
    let uri = format!("/api/projects/{id}/import");

    free.store(1500, Ordering::SeqCst);
    let (status, body) = app.request(Method::POST, &uri, Some(import.clone())).await;
    assert_eq!(status, StatusCode::INSUFFICIENT_STORAGE);
    assert_eq!(
        body["error"]["details"],
        json!({ "needed_bytes": 800, "available_bytes": 500 })
    );
    let mut left: Vec<_> = std::fs::read_dir(app.state.paths.bundle(&bundle).unwrap())
        .unwrap()
        .map(|f| f.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["meta.json", "pack.zip"]);

    free.store(1800, Ordering::SeqCst);
    assert_eq!(app.post(&uri, import).await["imported"], 2);
}

#[tokio::test]
async fn updating_from_a_copy_needs_room_for_what_differs() {
    let (app, free) = app(u64::MAX).await;
    for (project, model) in [("keep", "old"), ("copy", "newer")] {
        app.write(&format!("{project}/model.stl"), model.as_bytes());
        app.write(&format!("{project}/same.txt"), &[b'x'; 5000]);
    }
    app.sync("full").await;
    let (keep, copy) = (app.project_in("keep").await, app.project_in("copy").await);
    let resolve =
        json!({ "keep_id": keep, "remove_ids": [copy], "update_from_id": copy, "remove": "trash" });

    free.store(1004, Ordering::SeqCst);
    let (status, body) = app
        .request(
            Method::POST,
            "/api/duplicates/resolve",
            Some(resolve.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::INSUFFICIENT_STORAGE, "{body}");
    assert_eq!(body["error"]["details"]["needed_bytes"], 5, "not same.txt");
    let model = |project: &str| std::fs::read(app.library().join(project).join("model.stl"));
    assert_eq!(model("keep").unwrap(), b"old");
    assert_eq!(model("copy").unwrap(), b"newer");

    free.store(1005, Ordering::SeqCst);
    app.post("/api/duplicates/resolve", resolve).await;
    assert_eq!(model("keep").unwrap(), b"newer");
}

#[tokio::test]
async fn a_url_import_that_runs_out_of_space_leaves_nothing() {
    use std::io::{Read, Write};
    // A site that serves two images; there is room for one.
    let site = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/a.jpg", site.local_addr().unwrap());
    std::thread::spawn(move || {
        for conn in site.incoming() {
            let mut conn = conn.unwrap();
            let _ = conn.read(&mut [0u8; 2048]);
            let _ = conn.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nimage",
            );
        }
    });
    let image = |name: &str| lima_importers::RemoteImage {
        url: url.clone(),
        name: name.into(),
    };
    let model = lima_importers::RemoteModel {
        source: lima_importers::Source::Printables,
        source_id: "1".into(),
        url: "https://www.printables.com/model/1".into(),
        name: "Boat".into(),
        description: String::new(),
        author: None,
        license: None,
        tags: vec![],
        images: vec![image("a.jpg"), image("b.jpg")],
        files: vec![],
    };

    // Each download looks at the disk twice: its size, then its first bytes.
    let looks = AtomicU64::new(0);
    let app = TestApp::with_disk(DiskGuard::with_free_space(1000, move |_| {
        let first = looks.fetch_add(1, Ordering::SeqCst) < 2;
        Some(if first { 1005 } else { 1000 })
    }))
    .await;
    let err = import_model_now(&app.state, model, vec![], Default::default(), None)
        .await
        .unwrap_err();
    assert!(matches!(err, ModelImportError::DiskFull), "{err:?}");
    assert_eq!(app.get("/api/projects").await["items"], json!([]));
    assert_eq!(std::fs::read_dir(app.library()).unwrap().count(), 0);
    assert_eq!(
        std::fs::read_dir(app.state.paths.bundles())
            .unwrap()
            .count(),
        0
    );
}
