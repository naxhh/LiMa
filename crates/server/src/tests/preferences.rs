//! Preferences: each user's own, merged field by field, and sent with the signed-in user.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use super::{ADMIN_PASSWORD, TestApp};

async fn save(app: &TestApp, cookie: &str, body: Value) -> (StatusCode, Value) {
    app.request_as(cookie, Method::PATCH, "/api/preferences", Some(body))
        .await
}

async fn mine(app: &TestApp, cookie: &str) -> Value {
    let (status, me) = app
        .request_as(cookie, Method::GET, "/api/auth/me", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{me}");
    me["preferences"].clone()
}

#[tokio::test]
async fn a_change_keeps_the_other_fields_and_other_users() {
    let app = TestApp::new().await;
    let vera = app.user_cookie("vera", "viewer").await;
    let mike = app.user_cookie("mike", "member").await;
    assert_eq!(mine(&app, &vera).await, json!({}));

    let (status, saved) = save(&app, &vera, json!({ "theme": "dark" })).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved, json!({ "theme": "dark" }));

    let both = json!({ "theme": "dark", "library_sort": "size-desc" });
    let (_, saved) = save(&app, &vera, json!({ "library_sort": "size-desc" })).await;
    assert_eq!(saved, both);
    assert_eq!(mine(&app, &vera).await, both);

    let (_, saved) = save(&app, &vera, json!({ "theme": "light" })).await;
    assert_eq!(
        saved,
        json!({ "theme": "light", "library_sort": "size-desc" })
    );
    assert_eq!(mine(&app, &mike).await, json!({}));
}

#[tokio::test]
async fn signing_in_returns_them() {
    let app = TestApp::new().await;
    let saved = json!({ "collection_sort": "name-asc" });
    save(&app, &app.admin_cookie(), saved.clone()).await;

    let (status, user) = app
        .send(TestApp::login_request("admin", ADMIN_PASSWORD))
        .await;
    assert_eq!(status, StatusCode::OK, "{user}");
    assert_eq!(user["preferences"], saved);
}

#[tokio::test]
async fn bad_values_change_nothing() {
    let app = TestApp::new().await;
    let admin = app.admin_cookie();
    for sort in ["", "Size Desc", &"a".repeat(33)] {
        let (status, body) = save(&app, &admin, json!({ "library_sort": sort })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{sort:?}: {body}");
        assert_eq!(body["error"]["code"], "invalid_sort");
    }
    let (status, _) = save(&app, &admin, json!({ "theme": "sepia" })).await;
    assert!(status.is_client_error(), "{status}");
    assert_eq!(mine(&app, &admin).await, json!({}));
}
