//! A new collection whose import left it empty is deleted; one with projects stays.

use serde_json::json;

use super::TestApp;
use crate::collection_sync::delete_if_empty;

async fn collection(app: &TestApp, name: &str) -> String {
    app.post("/api/collections", json!({ "name": name })).await["id"]
        .as_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn deletes_an_empty_collection() {
    let app = TestApp::new().await;
    let id = collection(&app, "Descent").await;
    assert!(delete_if_empty(&app.state, &id).await);
    assert!(
        lima_db::queries::collections::get_collection(app.state.db.pool(), &id)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn keeps_a_collection_that_has_projects() {
    let app = TestApp::new().await;
    let id = collection(&app, "Descent").await;
    let project = app.project("Hero Dashboard").await;
    lima_db::queries::collections::add_project(
        app.state.db.pool(),
        &id,
        &project,
        "2026-12-22T00:00:00Z",
    )
    .await
    .unwrap();
    assert!(!delete_if_empty(&app.state, &id).await);
    assert!(
        lima_db::queries::collections::get_collection(app.state.db.pool(), &id)
            .await
            .unwrap()
            .is_some()
    );
}
