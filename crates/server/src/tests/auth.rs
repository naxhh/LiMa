//! Accounts: first-password bootstrap, login and sessions, the middleware, the Origin check
//! and `reset-password`.

use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};
use serde_json::{Value, json};

use super::{ADMIN_PASSWORD, TestApp, cookie_pair};
use crate::auth::{bootstrap, password};

/// A migrated database where nothing has run at startup yet.
async fn fresh_db() -> (lima_db::Db, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("lima-auth-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = lima_db::Db::connect(&format!(
        "sqlite:{}?mode=rwc",
        dir.join("lima.db").display()
    ))
    .await
    .unwrap();
    db.migrate().await.unwrap();
    (db, dir)
}

async fn admin_hash(db: &lima_db::Db) -> Option<String> {
    sqlx::query_scalar("SELECT password_hash FROM users WHERE username = 'admin'")
        .fetch_one(db.pool())
        .await
        .unwrap()
}

#[tokio::test]
async fn migration_seeds_the_admin_without_a_password() {
    let (db, dir) = fresh_db().await;
    let (role, must_change, hash, id): (String, bool, Option<String>, String) = sqlx::query_as(
        "SELECT role, must_change_password, password_hash, id FROM users WHERE username = 'admin'",
    )
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!((role.as_str(), must_change, hash), ("admin", true, None));
    assert_eq!(id.len(), 36);
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(count, 1);
    // Usernames are unique whatever the case.
    let dup = sqlx::query("INSERT INTO users (id, username, role, created_at, updated_at) VALUES ('x', 'ADMIN', 'viewer', '', '')").execute(db.pool()).await;
    assert!(dup.is_err());
    let bad_role = sqlx::query("INSERT INTO users (id, username, role, created_at, updated_at) VALUES ('y', 'bob', 'root', '', '')").execute(db.pool()).await;
    assert!(bad_role.is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn bootstrap_generates_a_random_password_once() {
    let (db, dir) = fresh_db().await;
    let done = bootstrap::ensure_first_passwords(db.pool(), None)
        .await
        .unwrap();
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].username, "admin");
    let generated = done[0]
        .generated
        .clone()
        .expect("a generated password is shown");
    assert!(password::validate(&generated).is_ok());

    let hash = admin_hash(&db).await.unwrap();
    assert!(hash.starts_with("$argon2id$"));
    assert!(password::verify(&generated, &hash));
    let must_change: bool =
        sqlx::query_scalar("SELECT must_change_password FROM users WHERE username = 'admin'")
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert!(must_change);

    // A restart finds a password and does nothing, even with the variable set.
    assert!(
        bootstrap::ensure_first_passwords(db.pool(), None)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        bootstrap::ensure_first_passwords(db.pool(), Some("another-password"))
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(admin_hash(&db).await.unwrap(), hash);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn bootstrap_uses_the_configured_password_only_the_first_time() {
    let (db, dir) = fresh_db().await;
    let done = bootstrap::ensure_first_passwords(db.pool(), Some("from-the-environment"))
        .await
        .unwrap();
    assert_eq!(done.len(), 1);
    assert!(
        done[0].generated.is_none(),
        "a configured password is never echoed"
    );
    let hash = admin_hash(&db).await.unwrap();
    assert!(password::verify("from-the-environment", &hash));

    assert!(
        bootstrap::ensure_first_passwords(db.pool(), Some("changed-in-the-environment"))
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        admin_hash(&db).await.unwrap(),
        hash,
        "the variable is ignored once a password exists"
    );
    let must_change: bool =
        sqlx::query_scalar("SELECT must_change_password FROM users WHERE username = 'admin'")
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert!(must_change);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn bootstrap_refuses_a_short_configured_password() {
    let (db, dir) = fresh_db().await;
    let err = bootstrap::ensure_first_passwords(db.pool(), Some("short"))
        .await
        .unwrap_err();
    assert!(err.contains("LIMA_ADMIN_PASSWORD"), "{err}");
    assert!(admin_hash(&db).await.is_none());
    let _ = std::fs::remove_dir_all(dir);
}

async fn login(
    app: &TestApp,
    username: &str,
    password: &str,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    let (status, headers, body) = app
        .anonymous(TestApp::login_request(username, password))
        .await;
    (
        status,
        headers,
        serde_json::from_slice(&body).unwrap_or(Value::Null),
    )
}

async fn anon_get(app: &TestApp, uri: &str, cookie: Option<&str>) -> (StatusCode, Value) {
    let mut req = Request::get(uri);
    if let Some(c) = cookie {
        req = req.header("cookie", c);
    }
    let (status, _, body) = app.anonymous(req.body(Body::empty()).unwrap()).await;
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

#[tokio::test]
async fn login_me_and_logout() {
    let app = TestApp::new().await;

    let (status, body) = anon_get(&app, "/api/auth/me", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "unauthenticated");

    // The username is case-insensitive.
    let (status, headers, user) = login(&app, " ADMIN ", ADMIN_PASSWORD).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (user["username"].as_str(), user["role"].as_str()),
        (Some("admin"), Some("admin"))
    );
    assert_eq!(user["must_change_password"], false);
    assert!(user.get("password_hash").is_none());
    let set_cookie = headers
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    for flag in ["HttpOnly", "SameSite=Lax", "Path=/", "Max-Age=2592000"] {
        assert!(set_cookie.contains(flag), "{set_cookie}");
    }
    assert!(!set_cookie.contains("Secure"));
    let cookie = cookie_pair(&headers).unwrap();

    // Only the hash of the token is stored.
    let token = cookie.strip_prefix("lima_session=").unwrap();
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM sessions")
        .fetch_all(app.state.db.pool())
        .await
        .unwrap();
    assert!(ids.iter().all(|id| id.len() == 64 && id != token));
    assert!(ids.contains(&crate::auth::session::token_id(token)));
    let method: String = sqlx::query_scalar("SELECT auth_method FROM sessions LIMIT 1")
        .fetch_one(app.state.db.pool())
        .await
        .unwrap();
    assert_eq!(method, "password");

    let (status, me) = anon_get(&app, "/api/auth/me", Some(&cookie)).await;
    assert_eq!(
        (status, me["username"].as_str()),
        (StatusCode::OK, Some("admin"))
    );

    let req = Request::post("/api/auth/logout")
        .header("cookie", &cookie)
        .header("host", "localhost")
        .header("origin", "http://localhost")
        .body(Body::empty())
        .unwrap();
    let (status, headers, _) = app.anonymous(req).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(
        headers
            .get("set-cookie")
            .unwrap()
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
    );
    assert_eq!(
        anon_get(&app, "/api/auth/me", Some(&cookie)).await.0,
        StatusCode::UNAUTHORIZED,
        "the session is gone server-side"
    );
}

#[tokio::test]
async fn the_cookie_is_secure_behind_https() {
    let app = TestApp::new().await;
    let mut req = TestApp::login_request("admin", ADMIN_PASSWORD);
    req.headers_mut()
        .insert("x-forwarded-proto", "https".parse().unwrap());
    let (status, headers, _) = app.anonymous(req).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers
            .get("set-cookie")
            .unwrap()
            .to_str()
            .unwrap()
            .contains("; Secure")
    );
}

#[tokio::test]
async fn wrong_credentials_are_refused_alike() {
    let app = TestApp::new().await;
    for (user, pass) in [
        ("admin", "wrong-password"),
        ("nobody", ADMIN_PASSWORD),
        ("admin", ""),
    ] {
        let (status, headers, body) = login(&app, user, pass).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{user}");
        assert_eq!(body["error"]["code"], "invalid_credentials");
        assert!(headers.get("set-cookie").is_none());
    }
}

#[tokio::test]
async fn disabled_users_cannot_sign_in_or_keep_a_session() {
    let app = TestApp::new().await;
    let cookie = app.login_cookie("admin", ADMIN_PASSWORD).await;
    sqlx::query("UPDATE users SET disabled = 1")
        .execute(app.state.db.pool())
        .await
        .unwrap();
    assert_eq!(
        login(&app, "admin", ADMIN_PASSWORD).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        anon_get(&app, "/api/projects", Some(&cookie)).await.0,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn repeated_failures_lock_the_username_and_address_out() {
    let app = TestApp::new().await;
    for _ in 0..5 {
        assert_eq!(
            login(&app, "admin", "wrong-password").await.0,
            StatusCode::UNAUTHORIZED
        );
    }
    let (status, headers, body) = login(&app, "Admin", ADMIN_PASSWORD).await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "even the right password waits"
    );
    assert_eq!(body["error"]["code"], "too_many_attempts");
    assert!(headers.get("retry-after").is_some());

    // Another address is not affected.
    let mut req = TestApp::login_request("admin", ADMIN_PASSWORD);
    req.headers_mut()
        .insert("x-forwarded-for", "203.0.113.9".parse().unwrap());
    assert_eq!(app.anonymous(req).await.0, StatusCode::OK);
}

#[tokio::test]
async fn an_oversized_login_is_refused_and_never_locks_anything() {
    let app = TestApp::new().await;

    // Over the body limit: refused before it is read.
    let huge = "x".repeat(64 * 1024);
    assert_eq!(
        login(&app, &huge, "wrong-password").await.0,
        StatusCode::PAYLOAD_TOO_LARGE
    );

    // Small enough for the body but over the username limit: the same 401 as any wrong login,
    // any number of times, and it never counts toward a lockout.
    let long = "x".repeat(129);
    for _ in 0..10 {
        let (status, _, body) = login(&app, &long, "wrong-password").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"]["code"], "invalid_credentials");
    }
    assert_eq!(login(&app, "admin", ADMIN_PASSWORD).await.0, StatusCode::OK);

    // A username at the limit is still an ordinary wrong login.
    let edge = "x".repeat(128);
    assert_eq!(
        login(&app, &edge, "wrong-password").await.0,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn a_success_clears_the_failures() {
    let app = TestApp::new().await;
    for _ in 0..4 {
        login(&app, "admin", "wrong-password").await;
    }
    assert_eq!(login(&app, "admin", ADMIN_PASSWORD).await.0, StatusCode::OK);
    for _ in 0..4 {
        login(&app, "admin", "wrong-password").await;
    }
    assert_eq!(login(&app, "admin", ADMIN_PASSWORD).await.0, StatusCode::OK);
}

#[tokio::test]
async fn everything_but_the_shell_needs_a_session() {
    let app = TestApp::new().await;
    app.write("a/a.stl", &super::stl());
    app.sync("incremental").await;
    std::fs::create_dir_all(app.state.paths.thumbnails()).unwrap();
    std::fs::write(app.state.paths.thumbnails().join("t.webp"), b"thumb").unwrap();

    for uri in [
        "/api/projects",
        "/api/stats",
        "/api/tags",
        "/api/collections",
        "/api/sync/status",
        "/openapi.json",
        "/docs/",
    ] {
        let (status, body) = anon_get(&app, uri, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri}");
        if uri.starts_with("/api") {
            assert_eq!(body["error"]["code"], "unauthenticated", "{uri}");
        }
    }
    for uri in ["/media/library/a/a.stl", "/media/thumbs/t.webp"] {
        let req = Request::get(uri).body(Body::empty()).unwrap();
        let (status, _, body) = app.anonymous(req).await;
        assert_eq!(
            (status, body.is_empty()),
            (StatusCode::UNAUTHORIZED, true),
            "{uri}"
        );
    }
    assert_eq!(anon_get(&app, "/api/health", None).await.0, StatusCode::OK);
    assert_ne!(
        anon_get(&app, "/", None).await.0,
        StatusCode::UNAUTHORIZED,
        "the shell is public"
    );
    assert_ne!(
        anon_get(&app, "/projects/abc", None).await.0,
        StatusCode::UNAUTHORIZED
    );

    let (status, _) = anon_get(&app, "/api/projects", Some("lima_session=forged")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // With the session, the same routes work.
    assert_eq!(
        app.request(Method::GET, "/api/projects", None).await.0,
        StatusCode::OK
    );
    assert_eq!(
        app.request(Method::GET, "/openapi.json", None).await.0,
        StatusCode::OK
    );
    let (status, bytes) = app
        .send_raw(
            Request::get("/media/library/a/a.stl")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!((status, bytes), (StatusCode::OK, super::stl()));
    let (status, bytes) = app
        .send_raw(
            Request::get("/media/thumbs/t.webp")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!((status, bytes), (StatusCode::OK, b"thumb".to_vec()));
}

#[tokio::test]
async fn expired_sessions_are_refused_and_cleaned_up_at_login() {
    let app = TestApp::new().await;
    let cookie = app.login_cookie("admin", ADMIN_PASSWORD).await;
    sqlx::query("UPDATE sessions SET expires_at = '2020-01-01T00:00:00Z'")
        .execute(app.state.db.pool())
        .await
        .unwrap();
    assert_eq!(
        anon_get(&app, "/api/projects", Some(&cookie)).await.0,
        StatusCode::UNAUTHORIZED
    );
    app.login_cookie("admin", ADMIN_PASSWORD).await;
    let left: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM sessions WHERE expires_at < '2021-01-01'")
            .fetch_one(app.state.db.pool())
            .await
            .unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn sessions_slide_but_not_on_every_request() {
    let app = TestApp::new().await;
    let cookie = app.login_cookie("admin", ADMIN_PASSWORD).await;
    let req = || {
        Request::get("/api/projects")
            .header("cookie", &cookie)
            .body(Body::empty())
            .unwrap()
    };

    // Just used: nothing is written and the cookie isn't sent again.
    let (_, headers, _) = app.anonymous(req()).await;
    assert!(headers.get("set-cookie").is_none());

    // Last seen long ago: the expiry moves and the cookie is renewed.
    sqlx::query("UPDATE sessions SET last_seen_at = '2020-01-01T00:00:00Z', expires_at = '2099-01-01T00:00:00Z'").execute(app.state.db.pool()).await.unwrap();
    let (status, headers, _) = app.anonymous(req()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cookie_pair(&headers).as_deref(), Some(cookie.as_str()));
    let id = crate::auth::session::token_id(cookie.strip_prefix("lima_session=").unwrap());
    let (last_seen, expires): (String, String) =
        sqlx::query_as("SELECT last_seen_at, expires_at FROM sessions WHERE id = ?1")
            .bind(id)
            .fetch_one(app.state.db.pool())
            .await
            .unwrap();
    assert!(last_seen.as_str() > "2025", "{last_seen}");
    assert!(
        expires.as_str() < "2099",
        "slid to 30 days from now, not left alone: {expires}"
    );
}

#[tokio::test]
async fn a_pending_password_change_blocks_everything_else() {
    let app = TestApp::new().await;
    sqlx::query("UPDATE users SET must_change_password = 1")
        .execute(app.state.db.pool())
        .await
        .unwrap();
    app.write("a/a.stl", &super::stl());

    let (status, body) = app.request(Method::GET, "/api/projects", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "password_change_required");
    assert_eq!(
        app.request(Method::POST, "/api/projects", Some(json!({ "name": "x" })))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        app.request(Method::GET, "/openapi.json", None).await.0,
        StatusCode::FORBIDDEN
    );
    let (status, _) = app
        .send_raw(
            Request::get("/media/library/a/a.stl")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, me) = app.request(Method::GET, "/api/auth/me", None).await;
    assert_eq!(
        (status, me["must_change_password"].clone()),
        (StatusCode::OK, json!(true))
    );
    assert_eq!(
        app.request(Method::GET, "/api/health", None).await.0,
        StatusCode::OK
    );

    let change =
        json!({ "current_password": ADMIN_PASSWORD, "new_password": "a brand new password" });
    assert_eq!(
        app.request(Method::POST, "/api/auth/change-password", Some(change))
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        app.request(Method::GET, "/api/projects", None).await.0,
        StatusCode::OK
    );
    assert_eq!(app.get("/api/auth/me").await["must_change_password"], false);
}

#[tokio::test]
async fn changing_the_password_signs_out_the_other_sessions() {
    let app = TestApp::new().await;
    let other = app.login_cookie("admin", ADMIN_PASSWORD).await;
    assert_eq!(
        anon_get(&app, "/api/auth/me", Some(&other)).await.0,
        StatusCode::OK
    );

    let change = |current: &str, new: &str| {
        Some(json!({ "current_password": current, "new_password": new }))
    };
    let post = |body| app.request(Method::POST, "/api/auth/change-password", body);

    let (status, body) = post(change("not the password", "a brand new password")).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("invalid_current_password"))
    );
    let (status, body) = post(change(ADMIN_PASSWORD, "too short")).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("password_too_short"))
    );
    let (status, body) = post(change(ADMIN_PASSWORD, ADMIN_PASSWORD)).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("password_unchanged"))
    );
    assert_eq!(
        anon_get(&app, "/api/auth/me", Some(&other)).await.0,
        StatusCode::OK,
        "failed attempts change nothing"
    );

    assert_eq!(
        post(change(ADMIN_PASSWORD, "a brand new password")).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        anon_get(&app, "/api/auth/me", Some(&other)).await.0,
        StatusCode::UNAUTHORIZED,
        "the other session is revoked"
    );
    assert_eq!(
        app.request(Method::GET, "/api/auth/me", None).await.0,
        StatusCode::OK,
        "this one stays"
    );
    assert_eq!(
        login(&app, "admin", ADMIN_PASSWORD).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        login(&app, "admin", "a brand new password").await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn changing_the_password_needs_a_session() {
    let app = TestApp::new().await;
    let body =
        json!({ "current_password": ADMIN_PASSWORD, "new_password": "a brand new password" })
            .to_string();
    let req = Request::post("/api/auth/change-password")
        .header("content-type", "application/json")
        .body(Body::from(body))
        .unwrap();
    assert_eq!(app.anonymous(req).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn writes_must_come_from_this_site() {
    let app = TestApp::new().await;
    let cookie = app.login_cookie("admin", ADMIN_PASSWORD).await;
    let counter = std::cell::Cell::new(0);
    let status = |headers: &[(&str, &str)]| {
        counter.set(counter.get() + 1);
        let mut req = Request::post("/api/projects")
            .header("content-type", "application/json")
            .header("cookie", &cookie);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let req = req
            .body(Body::from(
                json!({ "name": format!("project {}", counter.get()) }).to_string(),
            ))
            .unwrap();
        async { app.anonymous(req).await.0 }
    };

    assert_eq!(
        status(&[
            ("host", "lima.lan:6767"),
            ("origin", "https://evil.example")
        ])
        .await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        status(&[("host", "lima.lan:6767"), ("origin", "null")]).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        status(&[("host", "lima.lan:6767"), ("sec-fetch-site", "cross-site")]).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        status(&[("host", "lima.lan:6767")]).await,
        StatusCode::FORBIDDEN,
        "a cookie without an Origin"
    );
    assert_eq!(
        status(&[
            ("host", "lima.lan:6767"),
            ("origin", "http://lima.lan:6767")
        ])
        .await,
        StatusCode::CREATED
    );
    assert_eq!(
        status(&[
            ("host", "10.0.0.2"),
            ("x-forwarded-host", "lima.example"),
            ("origin", "https://lima.example")
        ])
        .await,
        StatusCode::CREATED
    );
    assert_eq!(
        status(&[("host", "lima.lan:6767"), ("sec-fetch-site", "same-origin")]).await,
        StatusCode::CREATED
    );

    // A forged login is refused too; reads are never checked.
    let mut forged = TestApp::login_request("admin", ADMIN_PASSWORD);
    forged
        .headers_mut()
        .insert("origin", "https://evil.example".parse().unwrap());
    assert_eq!(app.anonymous(forged).await.0, StatusCode::FORBIDDEN);
    let req = Request::get("/api/projects")
        .header("cookie", &cookie)
        .header("origin", "https://evil.example")
        .body(Body::empty())
        .unwrap();
    assert_eq!(app.anonymous(req).await.0, StatusCode::OK);
}

#[tokio::test]
async fn tools_without_a_session_can_still_write_where_no_session_is_needed() {
    // No cookie and no Origin passes the Origin check (login from a script, say).
    let app = TestApp::new().await;
    let req = Request::post("/api/auth/login")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "username": "admin", "password": ADMIN_PASSWORD }).to_string(),
        ))
        .unwrap();
    assert_eq!(app.anonymous(req).await.0, StatusCode::OK);
}

#[tokio::test]
async fn reset_password_sets_a_new_random_one() {
    let app = TestApp::new().await;
    let cookie = app.login_cookie("admin", ADMIN_PASSWORD).await;
    let pool = app.state.db.pool();

    let new = bootstrap::reset_password(pool, "ADMIN").await.unwrap();
    assert!(password::validate(&new).is_ok());
    assert_ne!(new, ADMIN_PASSWORD);
    assert_eq!(
        anon_get(&app, "/api/auth/me", Some(&cookie)).await.0,
        StatusCode::UNAUTHORIZED,
        "signed out everywhere"
    );
    assert_eq!(
        login(&app, "admin", ADMIN_PASSWORD).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, _, user) = login(&app, "admin", &new).await;
    assert_eq!(
        (status, user["must_change_password"].clone()),
        (StatusCode::OK, json!(true))
    );

    assert!(matches!(
        bootstrap::reset_password(pool, "ghost").await,
        Err(bootstrap::ResetError::UnknownUser)
    ));
}
