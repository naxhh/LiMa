//! Who created a project and who moved something to the trash: recorded for new rows, read
//! only, and never guessed for projects found on disk.

use axum::http::Method;
use serde_json::{Value, json};

use super::{TestApp, stl};

const GET: Method = Method::GET;
const POST: Method = Method::POST;
const DELETE: Method = Method::DELETE;

async fn ok(app: &TestApp, cookie: &str, method: Method, uri: &str, body: Option<Value>) -> Value {
    let (status, json) = app.request_as(cookie, method.clone(), uri, body).await;
    assert!(status.is_success(), "{method} {uri}: {status} {json}");
    json
}

async fn create(app: &TestApp, cookie: &str, name: &str) -> String {
    ok(
        app,
        cookie,
        POST,
        "/api/projects",
        Some(json!({ "name": name })),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_string()
}

/// `created_by` of a project, from its detail and from the list.
async fn creator(app: &TestApp, cookie: &str, id: &str) -> (Value, Value) {
    let detail =
        ok(app, cookie, GET, &format!("/api/projects/{id}"), None).await["created_by"].clone();
    let list = ok(app, cookie, GET, "/api/projects?limit=100", None).await;
    let item = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .expect("in the list");
    (detail, item["created_by"].clone())
}

#[tokio::test]
async fn a_project_remembers_who_created_it() {
    let app = TestApp::new().await;
    let (ana, ben) = (
        app.user_cookie("ana", "member").await,
        app.user_cookie("ben", "member").await,
    );
    let admin = app.admin_cookie();
    let (a, b, c) = (
        create(&app, &ana, "Ana's").await,
        create(&app, &ben, "Ben's").await,
        create(&app, &admin, "Admin's").await,
    );

    assert_eq!(creator(&app, &ben, &a).await, (json!("ana"), json!("ana")));
    assert_eq!(creator(&app, &ana, &b).await, (json!("ben"), json!("ben")));
    assert_eq!(
        creator(&app, &ana, &c).await,
        (json!("admin"), json!("admin"))
    );

    // Editing it, or someone else adding a file, doesn't change it.
    ok(
        &app,
        &ben,
        Method::PATCH,
        &format!("/api/projects/{a}"),
        Some(json!({ "name": "Renamed" })),
    )
    .await;
    assert_eq!(creator(&app, &ana, &a).await.0, json!("ana"));
}

#[tokio::test]
async fn projects_found_on_disk_have_no_creator() {
    let app = TestApp::new().await;
    let ana = app.user_cookie("ana", "member").await;
    app.write("scanned/a.stl", &stl());
    app.sync("incremental").await;
    let scanned = app.project_in("scanned").await;
    let made = create(&app, &ana, "made").await;

    assert_eq!(
        creator(&app, &ana, &scanned).await,
        (Value::Null, Value::Null)
    );
    assert_eq!(creator(&app, &ana, &made).await.0, json!("ana"));

    // A later scan of the made project (it gets a file) doesn't touch who created it.
    app.write("made/b.stl", &stl());
    app.sync("full").await;
    assert_eq!(creator(&app, &ana, &made).await.0, json!("ana"));
}

#[tokio::test]
async fn the_trash_records_who_deleted_and_a_restore_keeps_the_creator() {
    let app = TestApp::new().await;
    let (ana, ben) = (
        app.user_cookie("ana", "member").await,
        app.user_cookie("ben", "member").await,
    );
    let one = create(&app, &ana, "one").await;
    app.write("scanned/a.stl", &stl());
    app.sync("incremental").await;
    let scanned = app.project_in("scanned").await;

    let deleted = ok(&app, &ben, DELETE, &format!("/api/projects/{one}"), None).await;
    let bulk = ok(
        &app,
        &ana,
        POST,
        "/api/projects/bulk",
        Some(json!({ "project_ids": [scanned], "action": "delete" })),
    )
    .await;

    let trash = ok(&app, &ana, GET, "/api/trash", None).await;
    let by = |id: &str| {
        trash["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == id)
            .unwrap()["deleted_by"]
            .clone()
    };
    assert_eq!(by(deleted["trash_id"].as_str().unwrap()), json!("ben"));
    assert_eq!(by(bulk["trash_ids"][0].as_str().unwrap()), json!("ana"));

    // Restored by a third user: still created by ana.
    let restored = ok(
        &app,
        &app.admin_cookie(),
        POST,
        &format!(
            "/api/trash/{}/restore",
            deleted["trash_id"].as_str().unwrap()
        ),
        None,
    )
    .await;
    assert_eq!(
        creator(&app, &ana, restored["project_id"].as_str().unwrap()).await,
        (json!("ana"), json!("ana"))
    );
    // The scanned one comes back without a creator, as it went.
    let restored = ok(
        &app,
        &ana,
        POST,
        &format!(
            "/api/trash/{}/restore",
            bulk["trash_ids"][0].as_str().unwrap()
        ),
        None,
    )
    .await;
    assert_eq!(
        creator(&app, &ana, restored["project_id"].as_str().unwrap())
            .await
            .0,
        Value::Null
    );
}

#[tokio::test]
async fn a_trashed_file_records_who_deleted_it() {
    let app = TestApp::new().await;
    let ben = app.user_cookie("ben", "member").await;
    app.write("one/a.stl", &stl());
    app.sync("incremental").await;
    let id = app.project_in("one").await;
    let asset = app.get(&format!("/api/projects/{id}")).await["assets"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let deleted = ok(
        &app,
        &ben,
        DELETE,
        &format!("/api/projects/{id}/assets/{asset}"),
        None,
    )
    .await;
    let trash = ok(&app, &ben, GET, "/api/trash", None).await;
    assert_eq!(trash["items"][0]["id"], deleted["trash_id"]);
    assert_eq!(trash["items"][0]["deleted_by"], json!("ben"));
    assert!(trash["items"][0]["file_path"].is_string());
}

#[tokio::test]
async fn older_trash_items_have_no_deleter_and_older_snapshots_restore_without_a_creator() {
    let app = TestApp::new().await;
    let ana = app.user_cookie("ana", "member").await;
    let one = create(&app, &ana, "one").await;
    let trash_id = ok(&app, &ana, DELETE, &format!("/api/projects/{one}"), None).await["trash_id"]
        .as_str()
        .unwrap()
        .to_string();

    // As if it had been trashed before this change: no deleter and a snapshot without the field.
    let snapshot: String = sqlx::query_scalar("SELECT snapshot FROM trash WHERE id = ?1")
        .bind(&trash_id)
        .fetch_one(app.state.db.pool())
        .await
        .unwrap();
    let mut snapshot: Value = serde_json::from_str(&snapshot).unwrap();
    assert_eq!(
        snapshot["projects"][0]["created_by"],
        json!("ana"),
        "the snapshot carries the creator"
    );
    snapshot["projects"][0]
        .as_object_mut()
        .unwrap()
        .remove("created_by");
    sqlx::query("UPDATE trash SET snapshot = ?2, deleted_by = NULL WHERE id = ?1")
        .bind(&trash_id)
        .bind(snapshot.to_string())
        .execute(app.state.db.pool())
        .await
        .unwrap();

    let trash = ok(&app, &ana, GET, "/api/trash", None).await;
    assert_eq!(trash["items"][0]["deleted_by"], Value::Null);
    let restored = ok(
        &app,
        &ana,
        POST,
        &format!("/api/trash/{trash_id}/restore"),
        None,
    )
    .await;
    let id = restored["project_id"].as_str().unwrap();
    assert_eq!(creator(&app, &ana, id).await, (Value::Null, Value::Null));
    assert_eq!(
        app.get(&format!("/api/projects/{id}")).await["name"],
        "one",
        "the rest of the snapshot still applies"
    );
}

#[tokio::test]
async fn backups_never_carry_who_created_a_project() {
    let app = TestApp::new().await;
    let ana = app.user_cookie("ana", "member").await;
    create(&app, &ana, "one").await;
    let backup = ok(&app, &app.admin_cookie(), GET, "/api/metadata/export", None).await;
    assert_eq!(backup["projects"][0]["name"], "one");
    assert!(
        backup["projects"][0].get("created_by").is_none(),
        "{backup}"
    );
}
