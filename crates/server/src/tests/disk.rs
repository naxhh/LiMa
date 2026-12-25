//! Writes that would fill a disk are refused (`LIMA_MIN_FREE_BYTES`).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use lima_domain::disk::DiskGuard;
use serde_json::Value;

use super::{TestApp, tus};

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
        serde_json::json!({ "needed_bytes": 501, "available_bytes": 500 })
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
