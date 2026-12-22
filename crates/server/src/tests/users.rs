//! User management: creating users, roles, disabling, revoking sessions, and the
//! last-admin and self protections.

use axum::http::{Method, StatusCode};
use lima_db::queries::users::{self, Updated};
use serde_json::{Value, json};

use super::{ADMIN_PASSWORD, TestApp};
use crate::auth::password;

async fn create(app: &TestApp, username: &str, role: &str) -> (StatusCode, Value) {
    app.request(
        Method::POST,
        "/api/users",
        Some(json!({ "username": username, "role": role })),
    )
    .await
}

async fn login(app: &TestApp, username: &str, password: &str) -> StatusCode {
    app.anonymous(TestApp::login_request(username, password))
        .await
        .0
}

#[tokio::test]
async fn creating_a_user_returns_a_temporary_password_once() {
    let app = TestApp::new().await;
    let (status, body) = create(&app, "  Ana.Lopez ", "member").await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["user"]["username"], "ana.lopez");
    assert_eq!(body["user"]["role"], "member");
    assert_eq!(
        (
            body["user"]["must_change_password"].clone(),
            body["user"]["disabled"].clone()
        ),
        (json!(true), json!(false))
    );
    let temporary = body["temporary_password"].as_str().unwrap().to_string();
    assert!(password::validate(&temporary).is_ok());

    // It is stored hashed and shown nowhere else.
    let stored: String =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE username = 'ana.lopez'")
            .fetch_one(app.state.db.pool())
            .await
            .unwrap();
    assert!(stored.starts_with("$argon2id$") && !stored.contains(&temporary));
    let listing = app.get("/api/users").await.to_string();
    assert!(
        !listing.contains(&temporary)
            && !listing.contains("argon2")
            && !listing.contains("password_hash"),
        "{listing}"
    );

    // The user signs in with it and must pick their own before anything else works.
    let cookie = app.login_cookie("ANA.LOPEZ", &temporary).await;
    let (status, body) = app
        .request_as(&cookie, Method::GET, "/api/projects", None)
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("password_change_required"))
    );
    let (status, _) = app
        .request_as(
            &cookie,
            Method::POST,
            "/api/auth/change-password",
            Some(json!({ "current_password": temporary, "new_password": "a-better-password" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        app.request_as(&cookie, Method::GET, "/api/projects", None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        app.request_as(
            &cookie,
            Method::POST,
            "/api/projects",
            Some(json!({ "name": "Mine" }))
        )
        .await
        .0,
        StatusCode::CREATED
    );
    assert_eq!(
        login(&app, "ana.lopez", &temporary).await,
        StatusCode::UNAUTHORIZED,
        "the temporary password is spent"
    );
}

#[tokio::test]
async fn usernames_follow_the_rules() {
    let app = TestApp::new().await;
    for bad in [
        "ab",
        "",
        "has space",
        "a/b",
        "ñandú",
        "a@b.c",
        &"x".repeat(33),
    ] {
        let (status, body) = create(&app, bad, "viewer").await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (StatusCode::BAD_REQUEST, Some("invalid_username")),
            "{bad:?}"
        );
    }
    for good in ["abc", "a.b_c-d", "user01", &"x".repeat(32)] {
        assert_eq!(
            create(&app, good, "viewer").await.0,
            StatusCode::CREATED,
            "{good:?}"
        );
    }
    // Unique whatever the case, the seeded admin included.
    for taken in ["abc", "ABC", "Admin", "ADMIN"] {
        let (status, body) = create(&app, taken, "member").await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (StatusCode::CONFLICT, Some("username_taken")),
            "{taken}"
        );
    }
    let (status, _) = create(&app, "someone", "root").await;
    assert!(status.is_client_error());
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(app.state.db.pool())
        .await
        .unwrap();
    assert_eq!(count, 1 + 4);
}

#[tokio::test]
async fn disabling_signs_the_user_out_and_blocks_sign_in() {
    let app = TestApp::new().await;
    let cookie = app.user_cookie("mike", "member").await;
    let second = app.login_cookie("mike", "test-user-password").await;
    let id = app.user_id("mike").await;
    assert_eq!(
        app.request_as(&cookie, Method::GET, "/api/projects", None)
            .await
            .0,
        StatusCode::OK
    );

    let (status, body) = app
        .request(
            Method::PATCH,
            &format!("/api/users/{id}"),
            Some(json!({ "disabled": true })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        (body["disabled"].clone(), body["active_sessions"].clone()),
        (json!(true), json!(0))
    );
    for c in [&cookie, &second] {
        assert_eq!(
            app.request_as(c, Method::GET, "/api/projects", None)
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            app.request_as(c, Method::GET, "/api/auth/me", None).await.0,
            StatusCode::UNAUTHORIZED
        );
    }
    let sessions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions WHERE user_id = ?1")
        .bind(&id)
        .fetch_one(app.state.db.pool())
        .await
        .unwrap();
    assert_eq!(sessions, 0);
    assert_eq!(
        login(&app, "mike", "test-user-password").await,
        StatusCode::UNAUTHORIZED
    );

    app.request(
        Method::PATCH,
        &format!("/api/users/{id}"),
        Some(json!({ "disabled": false })),
    )
    .await;
    assert_eq!(
        login(&app, "mike", "test-user-password").await,
        StatusCode::OK
    );
}

#[tokio::test]
async fn revoking_sessions_signs_the_user_out() {
    let app = TestApp::new().await;
    let one = app.user_cookie("mike", "member").await;
    let two = app.login_cookie("mike", "test-user-password").await;
    let id = app.user_id("mike").await;

    let (status, body) = app
        .request(
            Method::POST,
            &format!("/api/users/{id}/revoke-sessions"),
            None,
        )
        .await;
    assert_eq!(
        (status, body["revoked"].clone()),
        (StatusCode::OK, json!(2))
    );
    for c in [&one, &two] {
        assert_eq!(
            app.request_as(c, Method::GET, "/api/projects", None)
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        login(&app, "mike", "test-user-password").await,
        StatusCode::OK,
        "they can sign in again"
    );
    assert_eq!(
        app.request(Method::POST, "/api/users/nope/revoke-sessions", None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    // For yourself it keeps the session making the request.
    let other = app.login_cookie("admin", ADMIN_PASSWORD).await;
    let admin_id = app.user_id("admin").await;
    let (_, body) = app
        .request(
            Method::POST,
            &format!("/api/users/{admin_id}/revoke-sessions"),
            None,
        )
        .await;
    assert_eq!(body["revoked"], 1, "the other session only");
    assert_eq!(
        app.request_as(&other, Method::GET, "/api/projects", None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        app.request(Method::GET, "/api/projects", None).await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn admins_cannot_disable_or_demote_themselves() {
    let app = TestApp::new().await;
    let me = app.user_id("admin").await;
    for change in [
        json!({ "disabled": true }),
        json!({ "role": "member" }),
        json!({ "role": "viewer", "disabled": false }),
    ] {
        let (status, body) = app
            .request(
                Method::PATCH,
                &format!("/api/users/{me}"),
                Some(change.clone()),
            )
            .await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (StatusCode::CONFLICT, Some("cannot_change_self")),
            "{change}"
        );
    }
    // Another admin can still be changed by this one, and a no-op on yourself is fine.
    assert_eq!(
        app.request(
            Method::PATCH,
            &format!("/api/users/{me}"),
            Some(json!({ "role": "admin" }))
        )
        .await
        .0,
        StatusCode::OK
    );
    let (_, created) = create(&app, "second", "admin").await;
    let second = created["user"]["id"].as_str().unwrap();
    assert_eq!(
        app.request(
            Method::PATCH,
            &format!("/api/users/{second}"),
            Some(json!({ "role": "member" }))
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        app.request(
            Method::PATCH,
            "/api/users/nope",
            Some(json!({ "disabled": true }))
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn the_last_active_admin_cannot_be_disabled_or_demoted() {
    let app = TestApp::new().await;
    let pool = app.state.db.pool();
    let admin = app.user_id("admin").await;
    let now = crate::backups::now();

    for (role, disabled) in [("admin", true), ("member", false), ("viewer", true)] {
        assert_eq!(
            users::set_role_and_disabled(pool, &admin, role, disabled, &now)
                .await
                .unwrap(),
            Updated::LastAdmin,
            "{role} {disabled}"
        );
    }
    let (role, disabled): (String, bool) =
        sqlx::query_as("SELECT role, disabled FROM users WHERE id = ?1")
            .bind(&admin)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!((role.as_str(), disabled), ("admin", false));

    // With a second active admin either can go, but not both.
    let (_, created) = create(&app, "second", "admin").await;
    let second = created["user"]["id"].as_str().unwrap().to_string();
    assert_eq!(
        users::set_role_and_disabled(pool, &admin, "member", false, &now)
            .await
            .unwrap(),
        Updated::Done
    );
    assert_eq!(
        users::set_role_and_disabled(pool, &second, "admin", true, &now)
            .await
            .unwrap(),
        Updated::LastAdmin
    );
    // A disabled admin doesn't count.
    assert_eq!(
        users::set_role_and_disabled(pool, &admin, "admin", false, &now)
            .await
            .unwrap(),
        Updated::Done
    );
    assert_eq!(
        users::set_role_and_disabled(pool, &second, "admin", true, &now)
            .await
            .unwrap(),
        Updated::Done
    );
    assert_eq!(
        users::set_role_and_disabled(pool, &admin, "member", false, &now)
            .await
            .unwrap(),
        Updated::LastAdmin
    );
    assert_eq!(
        users::set_role_and_disabled(pool, "nope", "admin", false, &now)
            .await
            .unwrap(),
        Updated::NotFound
    );
}

#[tokio::test]
async fn only_admins_manage_users() {
    let app = TestApp::new().await;
    let member = app.user_cookie("mike", "member").await;
    let viewer = app.user_cookie("vera", "viewer").await;
    let id = app.user_id("mike").await;
    for cookie in [&member, &viewer] {
        assert_eq!(
            app.request_as(cookie, Method::GET, "/api/users", None)
                .await
                .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            app.request_as(
                cookie,
                Method::POST,
                "/api/users",
                Some(json!({ "username": "eve", "role": "admin" }))
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            app.request_as(
                cookie,
                Method::PATCH,
                &format!("/api/users/{id}"),
                Some(json!({ "role": "admin" }))
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
    }
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE username = 'eve'")
        .fetch_one(app.state.db.pool())
        .await
        .unwrap();
    assert_eq!(count, 0);

    // The listing shows who is who, admins first.
    let list = app.get("/api/users").await;
    let names: Vec<&str> = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["username"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["admin", "mike", "vera"]);
    assert_eq!(list["items"][1]["active_sessions"], 1);
}
