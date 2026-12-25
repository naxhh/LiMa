//! Roles: what viewers, members and admins may call, route by route, and the rules that
//! depend on the request (permanent deletes) or the owner (background jobs).

use std::collections::BTreeSet;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use utoipa::OpenApi;

use super::{TestApp, stl};
use crate::auth::Role::{self, Admin, Member, Viewer};

/// The role each route needs. `app::router` has the same three groups: a new route has to be
/// added here too (`every_route_is_in_the_table` fails otherwise).
const ROUTES: &[(&str, &str, Role)] = &[
    // Anyone signed in: browse, search, download, stats and the user's own favourites.
    ("GET", "/api/tokens", Viewer), // your own API tokens, from a browser session: see tests/tokens.rs
    ("POST", "/api/tokens", Viewer),
    ("DELETE", "/api/tokens/{token_id}", Viewer), // yours; admins can revoke any
    ("PATCH", "/api/preferences", Viewer),        // your own
    ("GET", "/api/stats", Viewer),
    ("GET", "/api/projects", Viewer),
    ("GET", "/api/projects/ids", Viewer),
    ("POST", "/api/projects/bulk", Viewer), // member, except favourite and unfavourite: see `bulk_is_for_members_except_favourites`
    ("POST", "/api/projects/download", Viewer),
    ("GET", "/api/projects/{project_id}", Viewer),
    ("PUT", "/api/projects/{project_id}/favourite", Viewer),
    ("DELETE", "/api/projects/{project_id}/favourite", Viewer),
    ("GET", "/api/projects/{project_id}/download", Viewer),
    (
        "GET",
        "/api/projects/{project_id}/assets/{asset_id}/zip",
        Viewer,
    ),
    (
        "GET",
        "/api/projects/{project_id}/assets/{asset_id}/zip/entry",
        Viewer,
    ),
    (
        "GET",
        "/api/projects/{project_id}/assets/{asset_id}/preview",
        Viewer,
    ),
    ("GET", "/api/tags", Viewer),
    ("GET", "/api/collections", Viewer),
    ("GET", "/api/collections/{collection_id}", Viewer),
    // Members and admins: change the library's content.
    ("POST", "/api/projects", Member),
    ("PATCH", "/api/projects/{project_id}", Member),
    ("DELETE", "/api/projects/{project_id}", Member), // to the trash; permanent deletes are admin: see `permanent_deletes_are_for_admins`
    ("POST", "/api/projects/{project_id}/import", Member),
    (
        "DELETE",
        "/api/projects/{project_id}/assets/{asset_id}",
        Member,
    ), // same
    ("POST", "/api/tags", Member),
    ("PATCH", "/api/tags/{tag_id}", Member),
    ("POST", "/api/collections", Member),
    ("PATCH", "/api/collections/{collection_id}", Member),
    ("DELETE", "/api/collections/{collection_id}", Member),
    ("POST", "/api/collections/{collection_id}/projects", Member),
    (
        "DELETE",
        "/api/collections/{collection_id}/projects/{project_id}",
        Member,
    ),
    ("GET", "/api/collections/{collection_id}/source", Member),
    ("PATCH", "/api/collections/{collection_id}/source", Member),
    (
        "POST",
        "/api/collections/{collection_id}/source/sync",
        Member,
    ),
    ("POST", "/api/bundles", Member),
    ("POST", "/api/bundles/new", Member),
    ("DELETE", "/api/bundles/{bundle_id}", Member),
    ("OPTIONS", "/api/uploads", Member),
    ("POST", "/api/uploads", Member),
    ("HEAD", "/api/uploads/{upload_id}", Member),
    ("PATCH", "/api/uploads/{upload_id}", Member),
    ("DELETE", "/api/uploads/{upload_id}", Member),
    ("POST", "/api/imports", Member),
    ("POST", "/api/imports/preview", Member),
    ("POST", "/api/imports/lookup", Member),
    ("GET", "/api/imports/{job_id}", Member),
    ("DELETE", "/api/imports/{job_id}", Member),
    ("POST", "/api/imports/collections", Member),
    ("POST", "/api/imports/collections/preview", Member),
    ("GET", "/api/imports/collections/{job_id}", Member),
    // The Bambu routes only set or clear the caller's own browser cookie: members need them for MakerWorld imports.
    ("GET", "/api/integrations/bambu/status", Member),
    ("POST", "/api/integrations/bambu/login", Member),
    ("POST", "/api/integrations/bambu/login/send-code", Member),
    ("POST", "/api/integrations/bambu/login/code", Member),
    ("POST", "/api/integrations/bambu/login/tfa", Member),
    ("POST", "/api/integrations/bambu/token", Member),
    ("POST", "/api/integrations/bambu/logout", Member),
    ("POST", "/api/integrations/bambu/save", Member),
    ("DELETE", "/api/integrations/bambu/token", Member),
    ("GET", "/api/integrations", Member),
    ("PUT", "/api/integrations/thingiverse/token", Member),
    ("DELETE", "/api/integrations/thingiverse/token", Member),
    ("PUT", "/api/integrations/printables/token", Member),
    ("DELETE", "/api/integrations/printables/token", Member),
    ("GET", "/api/trash", Member),
    ("POST", "/api/trash/{trash_id}/restore", Member),
    ("GET", "/api/duplicates", Member),
    ("POST", "/api/duplicates/resolve", Member), // permanent removals are admin
    ("POST", "/api/duplicates/dismiss", Member),
    ("DELETE", "/api/duplicates/dismissed", Member),
    // Admins only: operations on the library and the server, and users.
    ("GET", "/api/users", Admin),
    ("POST", "/api/users", Admin),
    ("PATCH", "/api/users/{user_id}", Admin),
    ("POST", "/api/users/{user_id}/revoke-sessions", Admin),
    ("GET", "/api/users/{user_id}/tokens", Admin),
    ("GET", "/api/metadata/export", Admin),
    ("POST", "/api/metadata/restore", Admin),
    ("GET", "/api/metadata/backups", Admin),
    ("POST", "/api/metadata/backups", Admin),
    ("GET", "/api/metadata/backups/{name}", Admin),
    ("POST", "/api/metadata/backups/{name}/restore", Admin),
    ("POST", "/api/tags/delete", Admin),
    ("DELETE", "/api/tags/{tag_id}", Admin),
    ("POST", "/api/tags/{tag_id}/merge", Admin),
    ("DELETE", "/api/trash", Admin),
    ("DELETE", "/api/trash/{trash_id}", Admin),
    ("GET", "/api/collection-syncs", Admin),
    ("GET", "/api/collection-syncs/runs/{run_id}", Admin),
    ("GET", "/api/sync/history", Admin),
    ("POST", "/api/sync/run", Admin),
    ("GET", "/api/sync/status", Admin),
    ("GET", "/api/sync/runs", Admin),
    ("GET", "/api/sync/runs/{run_id}", Admin),
    ("GET", "/api/sync/runs/{run_id}/events", Admin),
    ("GET", "/api/ignored-folders", Admin),
    ("DELETE", "/api/ignored-folders", Admin),
];

/// Open to everyone signed in (or not): they have their own tests, and calling them from the
/// table would sign the test users out.
const AUTH_ROUTES: &[(&str, &str)] = &[
    ("GET", "/api/health"),
    ("POST", "/api/auth/login"),
    ("POST", "/api/auth/logout"),
    ("GET", "/api/auth/me"),
    ("POST", "/api/auth/change-password"),
];

fn fill(template: &str) -> String {
    let mut out = String::new();
    let mut in_param = false;
    for c in template.chars() {
        match c {
            '{' => {
                in_param = true;
                out.push_str("nope");
            }
            '}' => in_param = false,
            _ if !in_param => out.push(c),
            _ => {}
        }
    }
    out
}

#[test]
fn every_route_is_in_the_table() {
    let listed: BTreeSet<(String, String)> = ROUTES
        .iter()
        .map(|(m, p, _)| (m.to_string(), p.to_string()))
        .chain(
            AUTH_ROUTES
                .iter()
                .map(|(m, p)| (m.to_string(), p.to_string())),
        )
        .collect();
    assert_eq!(
        listed.len(),
        ROUTES.len() + AUTH_ROUTES.len(),
        "a route is listed twice"
    );

    // Every documented operation has a row, and every row is a documented operation.
    let doc = crate::openapi::ApiDoc::openapi();
    let mut documented = BTreeSet::new();
    for (path, item) in &doc.paths.paths {
        let operations = [
            ("GET", &item.get),
            ("POST", &item.post),
            ("PUT", &item.put),
            ("DELETE", &item.delete),
            ("OPTIONS", &item.options),
            ("HEAD", &item.head),
            ("PATCH", &item.patch),
        ];
        for (method, operation) in operations {
            if operation.is_some() {
                documented.insert((method.to_string(), path.clone()));
            }
        }
    }
    let missing: Vec<_> = documented.difference(&listed).collect();
    assert!(
        missing.is_empty(),
        "documented routes with no role in the table: {missing:?}"
    );
    let unknown: Vec<_> = listed.difference(&documented).collect();
    assert!(
        unknown.is_empty(),
        "table rows that are not documented routes: {unknown:?}"
    );

    // A route that is in the router but not in the OpenAPI document is still caught: every
    // path written in `app.rs` has to be in the table.
    let table_paths: BTreeSet<&str> = listed.iter().map(|(_, p)| p.as_str()).collect();
    for line in include_str!("../app.rs").lines() {
        if let Some(rest) = line.trim().strip_prefix(".route(\"") {
            let path = format!("/api{}", rest.split('"').next().unwrap());
            assert!(
                table_paths.contains(path.as_str()),
                "route {path} in app.rs has no role in the table"
            );
        }
    }
}

struct Users {
    viewer: String,
    member: String,
    admin: String,
}

async fn users(app: &TestApp) -> Users {
    Users {
        viewer: app.user_cookie("vera", "viewer").await,
        member: app.user_cookie("mike", "member").await,
        admin: app.user_cookie("ada", "admin").await,
    }
}

#[tokio::test]
async fn each_route_answers_403_below_its_role() {
    let app = TestApp::new().await;
    let u = users(&app).await;
    for (method, template, min) in ROUTES {
        let uri = fill(template);
        for (role, cookie) in [(Viewer, &u.viewer), (Member, &u.member), (Admin, &u.admin)] {
            let method = Method::from_bytes(method.as_bytes()).unwrap();
            let body = match *template {
                "/api/projects/bulk" => {
                    Some(json!({ "project_ids": ["nope"], "action": "favourite" }))
                }
                _ if method == Method::GET
                    || method == Method::HEAD
                    || method == Method::OPTIONS =>
                {
                    None
                }
                _ => Some(json!({})),
            };
            let (status, body) = app.request_as(cookie, method.clone(), &uri, body).await;
            if role.at_least(*min) {
                assert!(
                    status != StatusCode::FORBIDDEN && status != StatusCode::UNAUTHORIZED,
                    "{method} {uri} as {role:?}: {status} {body}"
                );
            } else {
                assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri} as {role:?}");
                if method != Method::HEAD {
                    assert_eq!(
                        body["error"]["code"], "insufficient_role",
                        "{method} {uri} as {role:?}"
                    );
                }
            }
        }
    }
    app.state.sync.wait_idle().await;
}

#[tokio::test]
async fn the_api_docs_are_for_admins() {
    let app = TestApp::new().await;
    let u = users(&app).await;
    for uri in ["/openapi.json", "/docs/", "/docs"] {
        for cookie in [&u.viewer, &u.member] {
            let (status, _) = app.request_as(cookie, Method::GET, uri, None).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
        }
        let (status, _) = app.request_as(&u.admin, Method::GET, uri, None).await;
        assert!(
            status.is_success() || status.is_redirection(),
            "{uri}: {status}"
        );
    }
    let (status, _, _) = app
        .anonymous(
            axum::http::Request::get("/openapi.json")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn everyone_can_browse_and_download_media() {
    let app = TestApp::new().await;
    app.write("box/box.stl", &stl());
    app.sync("incremental").await;
    let id = app.project_in("box").await;
    let u = users(&app).await;
    for cookie in [&u.viewer, &u.member, &u.admin] {
        let (status, list) = app
            .request_as(cookie, Method::GET, "/api/projects", None)
            .await;
        assert_eq!(
            (status, list["items"].as_array().map(Vec::len)),
            (StatusCode::OK, Some(1))
        );
        assert_eq!(
            app.request_as(cookie, Method::GET, &format!("/api/projects/{id}"), None)
                .await
                .0,
            StatusCode::OK
        );
        assert_eq!(
            app.request_as(
                cookie,
                Method::GET,
                &format!("/api/projects/{id}/download"),
                None
            )
            .await
            .0,
            StatusCode::OK
        );
        assert_eq!(
            app.request_as(cookie, Method::GET, "/api/stats", None)
                .await
                .0,
            StatusCode::OK
        );
        assert_eq!(
            app.request_as(cookie, Method::GET, "/media/library/box/box.stl", None)
                .await
                .0,
            StatusCode::OK
        );
        // Favourites are every role's own.
        assert_eq!(
            app.request_as(
                cookie,
                Method::PUT,
                &format!("/api/projects/{id}/favourite"),
                None
            )
            .await
            .0,
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            app.request_as(
                cookie,
                Method::DELETE,
                &format!("/api/projects/{id}/favourite"),
                None
            )
            .await
            .0,
            StatusCode::NO_CONTENT
        );
    }
}

#[tokio::test]
async fn bulk_is_for_members_except_favourites() {
    let app = TestApp::new().await;
    app.write("box/box.stl", &stl());
    app.sync("incremental").await;
    let id = app.project_in("box").await;
    let u = users(&app).await;
    let bulk = |action: Value| {
        let mut body = json!({ "project_ids": [id] });
        body.as_object_mut()
            .unwrap()
            .extend(action.as_object().unwrap().clone());
        body
    };
    for action in [
        json!({ "action": "favourite" }),
        json!({ "action": "unfavourite" }),
    ] {
        let (status, body) = app
            .request_as(
                &u.viewer,
                Method::POST,
                "/api/projects/bulk",
                Some(bulk(action)),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    for action in [
        json!({ "action": "add_tags", "tags": ["x"] }),
        json!({ "action": "delete" }),
        json!({ "action": "remove_keep_files" }),
    ] {
        let (status, body) = app
            .request_as(
                &u.viewer,
                Method::POST,
                "/api/projects/bulk",
                Some(bulk(action.clone())),
            )
            .await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (StatusCode::FORBIDDEN, Some("insufficient_role")),
            "{action}"
        );
    }
    // Members can tag; keeping the files is not undoable, so it is for admins.
    let (status, _) = app
        .request_as(
            &u.member,
            Method::POST,
            "/api/projects/bulk",
            Some(bulk(json!({ "action": "add_tags", "tags": ["x"] }))),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = app
        .request_as(
            &u.member,
            Method::POST,
            "/api/projects/bulk",
            Some(bulk(json!({ "action": "remove_keep_files" }))),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // Deleting goes to the trash for a member.
    let (status, body) = app
        .request_as(
            &u.member,
            Method::POST,
            "/api/projects/bulk",
            Some(bulk(json!({ "action": "delete" }))),
        )
        .await;
    assert_eq!(
        (status, body["trash_ids"].as_array().map(Vec::len)),
        (StatusCode::OK, Some(1)),
        "{body}"
    );
}

/// Only a move to the trash can be undone; every other delete needs an admin.
#[tokio::test]
async fn permanent_deletes_are_for_admins() {
    // Trash on: members move projects and files to it, but can't skip it with `files=keep`.
    let app = TestApp::new().await;
    app.write("a/a.stl", &stl());
    app.write("a/photo.jpg", b"jpg");
    app.write("b/b.stl", &stl());
    app.write("c/c.stl", &stl());
    app.sync("incremental").await;
    let (a, b, c) = (
        app.project_in("a").await,
        app.project_in("b").await,
        app.project_in("c").await,
    );
    let member = app.user_cookie("mike", "member").await;

    let (status, body) = app
        .request_as(
            &member,
            Method::DELETE,
            &format!("/api/projects/{b}?files=keep"),
            None,
        )
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("insufficient_role"))
    );
    assert!(app.library().join("b").exists());
    let (status, body) = app
        .request_as(&member, Method::DELETE, &format!("/api/projects/{b}"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["trash_id"].is_string());
    let photo = app.get(&format!("/api/projects/{a}")).await["assets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["file_path"] == "photo.jpg")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, body) = app
        .request_as(
            &member,
            Method::DELETE,
            &format!("/api/projects/{a}/assets/{photo}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["trash_id"].is_string());
    // Restoring is for members; emptying and purging are not.
    let trash = app.get("/api/trash").await;
    let trash_id = trash["items"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(
        app.request_as(
            &member,
            Method::DELETE,
            &format!("/api/trash/{trash_id}"),
            None
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        app.request_as(&member, Method::DELETE, "/api/trash", None)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        app.request_as(
            &member,
            Method::POST,
            &format!("/api/trash/{trash_id}/restore"),
            Some(json!({}))
        )
        .await
        .0,
        StatusCode::OK
    );
    // `files=keep` for an admin works.
    let (status, _) = app
        .request(
            Method::DELETE,
            &format!("/api/projects/{c}?files=keep"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // Trash off: a delete is final, so members can't do it any way.
    let app = TestApp::with_trash_days(0).await;
    app.write("a/a.stl", &stl());
    app.write("a/photo.jpg", b"jpg");
    app.write("b/b.stl", &stl());
    app.write("c/c.stl", &stl());
    app.write("d/d.stl", &stl());
    app.sync("incremental").await;
    let (a, b, c) = (
        app.project_in("a").await,
        app.project_in("b").await,
        app.project_in("c").await,
    );
    let photo = app.get(&format!("/api/projects/{a}")).await["assets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["file_path"] == "photo.jpg")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let member = app.user_cookie("mike", "member").await;

    let denied = |status: StatusCode| assert_eq!(status, StatusCode::FORBIDDEN);
    denied(
        app.request_as(&member, Method::DELETE, &format!("/api/projects/{b}"), None)
            .await
            .0,
    );
    denied(
        app.request_as(
            &member,
            Method::DELETE,
            &format!("/api/projects/{b}?files=delete"),
            None,
        )
        .await
        .0,
    );
    denied(
        app.request_as(
            &member,
            Method::DELETE,
            &format!("/api/projects/{a}/assets/{photo}"),
            None,
        )
        .await
        .0,
    );
    denied(
        app.request_as(
            &member,
            Method::POST,
            "/api/projects/bulk",
            Some(json!({ "project_ids": [b], "action": "delete" })),
        )
        .await
        .0,
    );
    assert!(
        app.library().join("b/b.stl").exists() && app.library().join("a/photo.jpg").exists(),
        "nothing was deleted"
    );

    // An admin can.
    assert_eq!(
        app.request(Method::DELETE, &format!("/api/projects/{b}"), None)
            .await
            .0,
        StatusCode::OK
    );
    assert!(!app.library().join("b").exists());
    assert_eq!(
        app.request(
            Method::DELETE,
            &format!("/api/projects/{a}/assets/{photo}"),
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    assert!(!app.library().join("a/photo.jpg").exists());
    let (status, _) = app
        .request(
            Method::POST,
            "/api/projects/bulk",
            Some(json!({ "project_ids": [c], "action": "delete" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!app.library().join("c").exists());
}

#[tokio::test]
async fn resolving_duplicates_follows_the_same_rule() {
    let app = TestApp::new().await;
    app.write("keep/a.stl", &stl());
    app.write("copy1/a.stl", &stl());
    app.write("copy2/a.stl", &stl());
    app.sync("incremental").await;
    let (keep, c1, c2) = (
        app.project_in("keep").await,
        app.project_in("copy1").await,
        app.project_in("copy2").await,
    );
    let member = app.user_cookie("mike", "member").await;

    let resolve = |ids: Vec<&str>, remove: &str| json!({ "keep_id": keep, "remove_ids": ids, "remove": remove });
    let (status, _) = app
        .request_as(
            &member,
            Method::POST,
            "/api/duplicates/resolve",
            Some(resolve(vec![&c1], "keep_files")),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = app
        .request_as(
            &member,
            Method::POST,
            "/api/duplicates/resolve",
            Some(resolve(vec![&c1], "trash")),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["trash_ids"].as_array().unwrap().len(), 1);

    let off = TestApp::with_trash_days(0).await;
    off.write("keep/a.stl", &stl());
    off.write("copy/a.stl", &stl());
    off.sync("incremental").await;
    let (keep, copy) = (off.project_in("keep").await, off.project_in("copy").await);
    let member = off.user_cookie("mike", "member").await;
    let body = json!({ "keep_id": keep, "remove_ids": [copy], "remove": "trash" });
    assert_eq!(
        off.request_as(
            &member,
            Method::POST,
            "/api/duplicates/resolve",
            Some(body.clone())
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert!(off.library().join("copy").exists());
    assert_eq!(
        off.request(Method::POST, "/api/duplicates/resolve", Some(body))
            .await
            .0,
        StatusCode::OK
    );
    let _ = c2;
}

#[tokio::test]
async fn members_can_change_content_but_not_merge_or_delete_tags() {
    let app = TestApp::new().await;
    let u = users(&app).await;
    let (status, tag) = app
        .request_as(
            &u.member,
            Method::POST,
            "/api/tags",
            Some(json!({ "name": "boats" })),
        )
        .await;
    assert!(status.is_success(), "{tag}");
    let tag_id = tag["id"].as_str().unwrap();
    assert_eq!(
        app.request_as(
            &u.member,
            Method::PATCH,
            &format!("/api/tags/{tag_id}"),
            Some(json!({ "color": "#ff0000" }))
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        app.request_as(
            &u.member,
            Method::DELETE,
            &format!("/api/tags/{tag_id}"),
            None
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        app.request_as(
            &u.viewer,
            Method::POST,
            "/api/tags",
            Some(json!({ "name": "nope" }))
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        app.request_as(
            &u.admin,
            Method::DELETE,
            &format!("/api/tags/{tag_id}"),
            None
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );

    let (status, _) = app
        .request_as(
            &u.member,
            Method::POST,
            "/api/projects",
            Some(json!({ "name": "Mine" })),
        )
        .await;
    assert!(status.is_success());
    assert_eq!(
        app.request_as(
            &u.viewer,
            Method::POST,
            "/api/projects",
            Some(json!({ "name": "Not mine" }))
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn a_role_change_applies_to_the_session_already_open() {
    let app = TestApp::new().await;
    let member = app.user_cookie("mike", "member").await;
    let id = app.user_id("mike").await;
    let create = |name: &str| Some(json!({ "name": name }));
    assert!(
        app.request_as(&member, Method::POST, "/api/projects", create("One"))
            .await
            .0
            .is_success()
    );

    let (status, _) = app
        .request(
            Method::PATCH,
            &format!("/api/users/{id}"),
            Some(json!({ "role": "viewer" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        app.request_as(&member, Method::POST, "/api/projects", create("Two"))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        app.request_as(&member, Method::GET, "/api/projects", None)
            .await
            .0,
        StatusCode::OK
    );
    let (_, me) = app
        .request_as(&member, Method::GET, "/api/auth/me", None)
        .await;
    assert_eq!(me["role"], "viewer");

    app.request(
        Method::PATCH,
        &format!("/api/users/{id}"),
        Some(json!({ "role": "admin" })),
    )
    .await;
    assert_eq!(
        app.request_as(&member, Method::GET, "/api/users", None)
            .await
            .0,
        StatusCode::OK
    );
}

fn collection_job(owner: Option<&str>) -> crate::collection_sync::CollectionJob {
    crate::collection_sync::CollectionJob {
        id: uuid::Uuid::new_v4().to_string(),
        collection_id: "c".into(),
        status: "complete".into(),
        total: 0,
        done: 0,
        imported: 0,
        linked: 0,
        removed: 0,
        failed: vec![],
        current: None,
        error: None,
        error_code: None,
        owner_id: owner.map(str::to_string),
        collection_removed: false,
        finished_at: None,
    }
}

#[tokio::test]
async fn jobs_belong_to_the_user_who_started_them() {
    let app = TestApp::new().await;
    let (alice, bob) = (
        app.user_cookie("alice", "member").await,
        app.user_cookie("bob", "member").await,
    );
    let admin = app.user_cookie("ada", "admin").await;
    let alice_id = app.user_id("alice").await;

    // Imports.
    let import = crate::routes::imports::start_job(&app.state, &alice_id, "p", 0);
    let uri = format!("/api/imports/{import}");
    assert_eq!(
        app.request_as(&alice, Method::GET, &uri, None).await.0,
        StatusCode::OK
    );
    assert_eq!(
        app.request_as(&admin, Method::GET, &uri, None).await.0,
        StatusCode::OK
    );
    let (status, body) = app.request_as(&bob, Method::GET, &uri, None).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("job_not_found"))
    );
    assert!(body.get("id").is_none());
    // Not even to discard it, or to resume it.
    assert_eq!(
        app.request_as(&bob, Method::DELETE, &uri, None).await.0,
        StatusCode::NOT_FOUND
    );
    assert!(app.state.imports.lock().unwrap().contains_key(&import));
    let resume = json!({ "url": "https://www.printables.com/model/1-x", "file_ids": [], "resume_job_id": import });
    assert_eq!(
        app.request_as(&bob, Method::POST, "/api/imports", Some(resume))
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    // Collection imports and syncs; the scheduled ones have no owner, so only admins see them.
    let mine = collection_job(Some(&alice_id));
    let scheduled = collection_job(None);
    for job in [&mine, &scheduled] {
        app.state
            .collection_jobs
            .lock()
            .unwrap()
            .insert(job.id.clone(), job.clone());
    }
    let uri =
        |j: &crate::collection_sync::CollectionJob| format!("/api/imports/collections/{}", j.id);
    assert_eq!(
        app.request_as(&alice, Method::GET, &uri(&mine), None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        app.request_as(&admin, Method::GET, &uri(&mine), None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        app.request_as(&bob, Method::GET, &uri(&mine), None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        app.request_as(&alice, Method::GET, &uri(&scheduled), None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        app.request_as(&admin, Method::GET, &uri(&scheduled), None)
            .await
            .0,
        StatusCode::OK
    );
}
