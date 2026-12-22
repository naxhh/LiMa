//! Duplicates: "keep one" can also update the kept project from a copy.

use axum::http::{Method, StatusCode};
use serde_json::json;

use super::{TestApp, stl};

#[tokio::test]
async fn update_from_copy_merges_files_and_metadata() {
    let app = TestApp::new().await;
    let mut changed = stl();
    *changed.last_mut().unwrap() = 7;

    app.write("keep/benchy.stl", &stl());
    app.write("keep/shared.txt", b"same");
    app.write("keep/keep-only.txt", b"keep");
    app.write("copy/benchy.stl", &changed);
    app.write("copy/extra.stl", &stl());
    app.write("copy/shared.txt", b"same");
    app.sync("incremental").await;

    let keep = app.project_in("keep").await;
    let copy = app.project_in("copy").await;
    let (status, _) = app
        .request(
            Method::PATCH,
            &format!("/api/projects/{copy}"),
            Some(json!({ "description": "From the copy", "tags": ["from-copy"] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = app
        .request(
            Method::POST,
            "/api/duplicates/resolve",
            Some(json!({ "keep_id": keep, "remove_ids": [copy], "remove": "keep_files", "update_from_id": copy })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["updated"]["added"], 1, "{body}");
    assert_eq!(body["updated"]["replaced"], 1, "{body}");
    assert_eq!(body["updated"]["unchanged"], 1, "{body}");

    // Same-name file replaced only because its content differs; files only the kept
    // project had are still there; the new file was added.
    assert_eq!(
        std::fs::read(app.library().join("keep/benchy.stl")).unwrap(),
        changed
    );
    assert_eq!(
        std::fs::read(app.library().join("keep/keep-only.txt")).unwrap(),
        b"keep"
    );
    assert!(app.library().join("keep/extra.stl").exists());
    assert!(
        app.library().join("copy/benchy.stl").exists(),
        "keep_files leaves the copy's folder"
    );

    let p = app.get(&format!("/api/projects/{keep}")).await;
    assert_eq!(p["description"], "From the copy");
    assert!(
        p["tags"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["name"] == "from-copy")
    );

    let (status, _) = app
        .request(Method::GET, &format!("/api/projects/{copy}"), None)
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "the copy is out of the library"
    );
}

#[tokio::test]
async fn update_from_a_bundle_replaces_only_changed_files() {
    let app = TestApp::new().await;
    let mut changed = stl();
    *changed.last_mut().unwrap() = 9;
    app.write("keep/benchy.stl", &stl());
    app.write("keep/shared.txt", b"same");
    app.write("keep/keep-only.txt", b"keep");
    app.sync("incremental").await;
    let keep = app.project_in("keep").await;

    let bundle = app
        .upload(&[
            ("benchy.stl", &changed),
            ("extra.stl", &stl()),
            ("shared.txt", b"same"),
        ])
        .await;
    let (rows, outcome) = crate::update::update_from_bundle(&app.state, &keep, &bundle)
        .await
        .unwrap();
    assert_eq!(
        (outcome.added, outcome.replaced, outcome.unchanged),
        (1, 1, 1)
    );
    assert_eq!(rows.len(), 3);
    assert_eq!(
        std::fs::read(app.library().join("keep/benchy.stl")).unwrap(),
        changed
    );
    assert_eq!(
        std::fs::read(app.library().join("keep/keep-only.txt")).unwrap(),
        b"keep"
    );
    assert!(app.library().join("keep/extra.stl").exists());

    let p = app.get(&format!("/api/projects/{keep}")).await;
    let files: Vec<&str> = p["assets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["file_path"].as_str().unwrap())
        .collect();
    assert!(
        files.contains(&"benchy.stl")
            && files.contains(&"extra.stl")
            && files.contains(&"keep-only.txt"),
        "{files:?}"
    );

    // What the duplicate dialog's "Update existing project" applies after the files.
    let model = lima_importers::RemoteModel {
        source: lima_importers::Source::Printables,
        source_id: "1".into(),
        url: "https://www.printables.com/model/1".into(),
        name: "Ignored name".into(),
        description: "Fresh description".into(),
        author: Some("someone".into()),
        license: Some("CC-BY".into()),
        tags: vec![],
        images: vec![],
        files: vec![],
    };
    crate::update::apply_import_metadata(
        &app.state,
        &keep,
        Some("Fresh description"),
        &["fresh".into()],
        &model,
    )
    .await
    .unwrap();
    let p = app.get(&format!("/api/projects/{keep}")).await;
    assert_eq!(p["name"], "keep", "the project name is never replaced");
    assert_eq!(p["description"], "Fresh description");
    assert_eq!(p["source_url"], "https://www.printables.com/model/1");
    assert_eq!(p["source_author"], "someone");
    assert_eq!(p["source_license"], "CC-BY");
    assert!(
        p["tags"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["name"] == "fresh")
    );
}

#[tokio::test]
async fn update_from_copy_requires_the_copy_to_be_removed() {
    let app = TestApp::new().await;
    let keep = app.project("Keep").await;
    let other = app.project("Other").await;
    let removed = app.project("Removed").await;
    let (status, body) = app
        .request(
            Method::POST,
            "/api/duplicates/resolve",
            Some(json!({ "keep_id": keep, "remove_ids": [removed], "remove": "keep_files", "update_from_id": other })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}
