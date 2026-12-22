//! Import lookup: which links the library already has, matched on the model id.

use axum::http::{Method, StatusCode};
use serde_json::json;

use super::TestApp;

async fn with_source(app: &TestApp, name: &str, url: &str) -> String {
    let id = app.project(name).await;
    lima_db::queries::projects_source::set_project_source(
        app.state.db.pool(),
        &id,
        url,
        None,
        None,
    )
    .await
    .unwrap();
    id
}

#[tokio::test]
async fn finds_projects_by_model_id_whatever_the_slug() {
    let app = TestApp::new().await;
    let printables = with_source(
        &app,
        "Gridfinity",
        "https://www.printables.com/model/481220-gridfinity-baseplate",
    )
    .await;
    let makerworld =
        with_source(&app, "Dragon", "https://makerworld.com/en/models/55-dragon").await;
    let thing = with_source(&app, "Vase", "https://www.thingiverse.com/thing:9001").await;

    let res = app
        .post(
            "/api/imports/lookup",
            json!({ "urls": [
                "https://www.printables.com/es/model/481220-renamed-upstream",
                "https://makerworld.com/zh/models/55",
                "https://www.thingiverse.com/thing:9001/files",
                "https://www.printables.com/model/48122-other-model",
                "https://makerworld.com/en/models/5-short-id",
                "https://example.com/model/1",
            ] }),
        )
        .await;
    let items = res["items"].as_array().unwrap();
    assert_eq!(items.len(), 6);

    assert_eq!(items[0]["kind"], "model");
    assert_eq!(items[0]["source"], "printables");
    assert_eq!(items[0]["source_id"], "481220");
    assert_eq!(items[0]["project"]["id"], printables.as_str());
    assert_eq!(items[0]["project"]["name"], "Gridfinity");
    assert_eq!(items[1]["project"]["id"], makerworld.as_str());
    assert_eq!(items[2]["project"]["id"], thing.as_str());

    // A longer or shorter id is a different model.
    assert!(items[3]["project"].is_null());
    assert!(items[4]["project"].is_null());
    assert_eq!(items[3]["kind"], "model");

    assert_eq!(items[5]["kind"], "unsupported");
    assert!(items[5]["source"].is_null());
}

#[tokio::test]
async fn finds_imported_collections() {
    let app = TestApp::new().await;
    let col = app
        .post("/api/collections", json!({ "name": "Workshop" }))
        .await["id"]
        .as_str()
        .unwrap()
        .to_string();
    lima_db::queries::collection_sources::create(
        app.state.db.pool(),
        &lima_db::queries::collection_sources::SourceRow {
            id: "src-1".into(),
            collection_id: col.clone(),
            source: "printables".into(),
            source_id: "77".into(),
            url: "https://www.printables.com/@zack/collections/77".into(),
            keep_in_sync: false,
            last_synced_at: None,
            last_error: None,
            created_at: crate::backups::now(),
        },
    )
    .await
    .unwrap();

    let res = app
        .post(
            "/api/imports/lookup",
            json!({ "urls": ["https://www.printables.com/@zack/collections/77", "https://www.printables.com/@zack/collections/78"] }),
        )
        .await;
    let items = res["items"].as_array().unwrap();
    assert_eq!(items[0]["kind"], "collection");
    assert_eq!(items[0]["collection"]["id"], col.as_str());
    assert_eq!(items[0]["collection"]["name"], "Workshop");
    assert_eq!(items[1]["kind"], "collection");
    assert!(items[1]["collection"].is_null());
}

#[tokio::test]
async fn refuses_too_many_links() {
    let app = TestApp::new().await;
    let urls: Vec<String> = (0..201)
        .map(|i| format!("https://www.printables.com/model/{i}"))
        .collect();
    let (status, body) = app
        .request(
            Method::POST,
            "/api/imports/lookup",
            Some(json!({ "urls": urls })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "too_many_urls");
}
