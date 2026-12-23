//! API tokens: creating and revoking them, acting as their user (roles included), and what
//! they never do (outlive a revoke, an expiry or a disabled account; show up in a response).

use axum::{
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode},
};
use serde_json::{Value, json};

use super::TestApp;

/// A request with `Authorization: Bearer`, and optionally an `Origin` (an extension's). No cookie.
pub(super) async fn bearer(
    app: &TestApp,
    token: &str,
    method: Method,
    uri: &str,
    origin: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, HeaderMap, Value) {
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header("host", "lima.lan:6767")
        .header("authorization", format!("Bearer {token}"));
    if let Some(origin) = origin {
        req = req.header("origin", origin);
    }
    let body = match body {
        Some(json) => {
            req = req.header("content-type", "application/json");
            Body::from(json.to_string())
        }
        None => Body::empty(),
    };
    let (status, headers, bytes) = app.anonymous(req.body(body).unwrap()).await;
    (
        status,
        headers,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

const EXTENSION: &str = "chrome-extension://abcdefghijklmnopabcdefghijklmnop";

/// Creates a token for the user behind `cookie`: `(token, id)`.
pub(super) async fn make_token(app: &TestApp, cookie: &str, name: &str) -> (String, String) {
    let (status, body) = app
        .request_as(
            cookie,
            Method::POST,
            "/api/tokens",
            Some(json!({ "name": name })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    (
        body["token"].as_str().unwrap().to_string(),
        body["item"]["id"].as_str().unwrap().to_string(),
    )
}

#[tokio::test]
async fn a_token_is_shown_once_and_stored_hashed() {
    let app = TestApp::new().await;
    let cookie = app.user_cookie("mike", "member").await;
    let (status, body) = app
        .request_as(
            &cookie,
            Method::POST,
            "/api/tokens",
            Some(json!({ "name": "  Browser extension " })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let token = body["token"].as_str().unwrap().to_string();
    assert!(token.starts_with("lima_") && token.len() > 40);
    assert_eq!(body["item"]["name"], "Browser extension");
    assert_eq!(body["item"]["hint"], &token[..8]);
    assert_eq!(
        (
            body["item"]["last_used_at"].clone(),
            body["item"]["expires_at"].clone(),
            body["item"]["expired"].clone()
        ),
        (Value::Null, Value::Null, json!(false))
    );

    // The list, the admin's list of the user and the user list never carry the value.
    let (_, list) = app
        .request_as(&cookie, Method::GET, "/api/tokens", None)
        .await;
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    let id = app.user_id("mike").await;
    let admin_view = app.get(&format!("/api/users/{id}/tokens")).await;
    for text in [
        list.to_string(),
        admin_view.to_string(),
        app.get("/api/users").await.to_string(),
        app.get("/api/auth/me").await.to_string(),
    ] {
        assert!(!text.contains(&token), "the token leaked: {text}");
    }

    // The database holds the SHA-256 only, in no column of the table.
    let rows: Vec<(String, String, String)> =
        sqlx::query_as("SELECT id, name || hint || created_at, token_hash FROM api_tokens")
            .fetch_all(app.state.db.pool())
            .await
            .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].2, crate::auth::token::hash(&token));
    assert!(
        !rows[0].0.contains(&token) && !rows[0].1.contains(&token) && !rows[0].2.contains(&token)
    );
}

#[tokio::test]
async fn names_expiry_and_the_limit_are_checked() {
    let app = TestApp::new().await;
    let cookie = app.user_cookie("mike", "member").await;
    for bad in [
        json!({ "name": "" }),
        json!({ "name": "   " }),
        json!({ "name": "x".repeat(65) }),
        json!({ "name": "tab\there" }),
    ] {
        let (status, body) = app
            .request_as(&cookie, Method::POST, "/api/tokens", Some(bad.clone()))
            .await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (StatusCode::BAD_REQUEST, Some("invalid_token_name")),
            "{bad}"
        );
    }
    for bad in [0, -1, 3651] {
        let (status, body) = app
            .request_as(
                &cookie,
                Method::POST,
                "/api/tokens",
                Some(json!({ "name": "t", "expires_in_days": bad })),
            )
            .await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (StatusCode::BAD_REQUEST, Some("invalid_expiry")),
            "{bad}"
        );
    }
    let (status, body) = app
        .request_as(
            &cookie,
            Method::POST,
            "/api/tokens",
            Some(json!({ "name": "x".repeat(64), "expires_in_days": 30 })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert!(body["item"]["expires_at"].is_string());

    for i in 1..crate::auth::token::MAX_PER_USER {
        make_token(&app, &cookie, &format!("t{i}")).await;
    }
    let (status, body) = app
        .request_as(
            &cookie,
            Method::POST,
            "/api/tokens",
            Some(json!({ "name": "one too many" })),
        )
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::CONFLICT, Some("too_many_tokens"))
    );
    // The limit is per user.
    let other = app.user_cookie("vera", "viewer").await;
    make_token(&app, &other, "mine").await;
}

#[tokio::test]
async fn a_token_acts_as_its_user_with_their_role() {
    let app = TestApp::new().await;
    let viewer = make_token(&app, &app.user_cookie("vera", "viewer").await, "viewer")
        .await
        .0;
    let member = make_token(&app, &app.user_cookie("mike", "member").await, "member")
        .await
        .0;
    let admin = make_token(&app, &app.admin_cookie(), "admin").await.0;

    let (status, _, me) = bearer(
        &app,
        &viewer,
        Method::GET,
        "/api/auth/me",
        Some(EXTENSION),
        None,
    )
    .await;
    assert_eq!(
        (status, me["username"].as_str(), me["role"].as_str()),
        (StatusCode::OK, Some("vera"), Some("viewer"))
    );

    let lookup = Some(json!({ "urls": ["https://www.printables.com/model/1-x"] }));
    // A viewer reads but can't import: a clear 403.
    assert_eq!(
        bearer(&app, &viewer, Method::GET, "/api/projects", None, None)
            .await
            .0,
        StatusCode::OK
    );
    let (status, _, body) = bearer(
        &app,
        &viewer,
        Method::POST,
        "/api/imports/lookup",
        Some(EXTENSION),
        lookup.clone(),
    )
    .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("insufficient_role"))
    );
    let (status, ..) = bearer(
        &app,
        &viewer,
        Method::POST,
        "/api/projects",
        Some(EXTENSION),
        Some(json!({ "name": "nope" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // A member imports, but isn't an admin.
    let (status, _, body) = bearer(
        &app,
        &member,
        Method::POST,
        "/api/imports/lookup",
        Some(EXTENSION),
        lookup,
    )
    .await;
    assert_eq!(
        (status, body["items"][0]["kind"].as_str()),
        (StatusCode::OK, Some("model")),
        "{body}"
    );
    let (status, _, body) = bearer(
        &app,
        &member,
        Method::POST,
        "/api/projects",
        Some(EXTENSION),
        Some(json!({ "name": "From the extension" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        bearer(&app, &member, Method::GET, "/api/users", None, None)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        bearer(&app, &member, Method::GET, "/api/sync/status", None, None)
            .await
            .0,
        StatusCode::FORBIDDEN
    );

    // An admin's token is an admin's, including the API docs.
    assert_eq!(
        bearer(&app, &admin, Method::GET, "/api/users", None, None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        bearer(&app, &admin, Method::GET, "/openapi.json", None, None)
            .await
            .0,
        StatusCode::OK
    );

    // Media is reachable too.
    assert_eq!(
        bearer(
            &app,
            &viewer,
            Method::GET,
            "/media/library/none.png",
            None,
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn a_role_change_applies_to_the_next_request() {
    let app = TestApp::new().await;
    let token = make_token(&app, &app.user_cookie("mike", "member").await, "t")
        .await
        .0;
    let lookup = || Some(json!({ "urls": [] }));
    assert_eq!(
        bearer(
            &app,
            &token,
            Method::POST,
            "/api/imports/lookup",
            None,
            lookup()
        )
        .await
        .0,
        StatusCode::OK
    );
    let id = app.user_id("mike").await;
    app.request(
        Method::PATCH,
        &format!("/api/users/{id}"),
        Some(json!({ "role": "viewer" })),
    )
    .await;
    assert_eq!(
        bearer(
            &app,
            &token,
            Method::POST,
            "/api/imports/lookup",
            None,
            lookup()
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn revoked_expired_unknown_and_disabled_tokens_get_401() {
    let app = TestApp::new().await;
    let cookie = app.user_cookie("mike", "member").await;
    let (revoked, revoked_id) = make_token(&app, &cookie, "revoked").await;
    let (expired, expired_id) = make_token(&app, &cookie, "expired").await;
    let (disabled, _) = make_token(&app, &cookie, "disabled").await;
    let (live, _) = make_token(&app, &cookie, "live").await;
    let app_ref = &app;
    let get = |t: String| async move {
        bearer(app_ref, &t, Method::GET, "/api/auth/me", None, None).await
    };

    assert_eq!(get(revoked.clone()).await.0, StatusCode::OK);
    assert_eq!(
        app.request_as(
            &cookie,
            Method::DELETE,
            &format!("/api/tokens/{revoked_id}"),
            None
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    let (status, _, body) = get(revoked).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("invalid_token"))
    );

    sqlx::query("UPDATE api_tokens SET expires_at = '2020-01-01T00:00:00Z' WHERE id = ?1")
        .bind(&expired_id)
        .execute(app.state.db.pool())
        .await
        .unwrap();
    let (status, _, body) = get(expired).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("invalid_token"))
    );
    let (_, list) = app
        .request_as(&cookie, Method::GET, "/api/tokens", None)
        .await;
    let flagged: Vec<_> = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["expired"] == true)
        .map(|t| t["name"].clone())
        .collect();
    assert_eq!(
        flagged,
        vec![json!("expired")],
        "expired tokens stay listed, flagged"
    );

    for bad in [
        "",
        "lima_",
        "lima_nope",
        "not-a-token",
        "Bearer",
        &live[..live.len() - 1],
    ] {
        let (status, _, body) = get(bad.to_string()).await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (StatusCode::UNAUTHORIZED, Some("invalid_token")),
            "{bad:?}"
        );
    }
    assert!(
        !get("nope".into()).await.2.to_string().contains("nope\""),
        "the answer doesn't echo what was sent"
    );

    // Disabling the user stops every token of theirs, and enabling brings them back.
    let id = app.user_id("mike").await;
    app.request(
        Method::PATCH,
        &format!("/api/users/{id}"),
        Some(json!({ "disabled": true })),
    )
    .await;
    assert_eq!(get(disabled.clone()).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(get(live.clone()).await.0, StatusCode::UNAUTHORIZED);
    app.request(
        Method::PATCH,
        &format!("/api/users/{id}"),
        Some(json!({ "disabled": false })),
    )
    .await;
    assert_eq!(get(live).await.0, StatusCode::OK);
}

#[tokio::test]
async fn only_bearer_requests_skip_the_origin_check() {
    let app = TestApp::new().await;
    let cookie = app.user_cookie("mike", "member").await;
    let (token, _) = make_token(&app, &cookie, "ext").await;
    let create = |name: &str| Some(json!({ "name": name }));

    // An extension's origin, and a web page's: a valid token is enough.
    for (i, origin) in [
        EXTENSION,
        "moz-extension://6c2d1d1e-0000-4000-8000-000000000000",
        "https://evil.example",
    ]
    .into_iter()
    .enumerate()
    {
        let (status, _, body) = bearer(
            &app,
            &token,
            Method::POST,
            "/api/projects",
            Some(origin),
            create(&format!("p{i}")),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{origin}: {body}");
    }
    // The same write with the session cookie keeps the check.
    let mut req = Request::post("/api/projects")
        .header("host", "lima.lan:6767")
        .header("origin", EXTENSION)
        .header("cookie", &cookie)
        .header("content-type", "application/json");
    let (status, _, bytes) = app
        .anonymous(
            req.body(Body::from(json!({ "name": "cookie" }).to_string()))
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(String::from_utf8_lossy(&bytes).contains("origin_mismatch"));
    req = Request::post("/api/projects")
        .header("host", "lima.lan:6767")
        .header("origin", "http://lima.lan:6767")
        .header("cookie", &cookie)
        .header("content-type", "application/json");
    assert_eq!(
        app.anonymous(
            req.body(Body::from(json!({ "name": "cookie" }).to_string()))
                .unwrap()
        )
        .await
        .0,
        StatusCode::CREATED
    );

    // No credentials at all: a plain 401 whatever the origin, so a client with no token saved is told
    // to sign in. A forged login is still refused.
    let (status, _, bytes) = app
        .anonymous(
            Request::post("/api/projects")
                .header("host", "lima.lan:6767")
                .header("origin", EXTENSION)
                .header("content-type", "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(String::from_utf8_lossy(&bytes).contains("\"unauthenticated\""));
    let forged_login = Request::post("/api/auth/login")
        .header("host", "lima.lan:6767")
        .header("origin", EXTENSION)
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "username": "mike", "password": "test-user-password" }).to_string(),
        ))
        .unwrap();
    assert_eq!(app.anonymous(forged_login).await.0, StatusCode::FORBIDDEN);

    // An invalid token buys no exemption: it is a 401, and nothing is written.
    let (status, ..) = bearer(
        &app,
        "lima_forged",
        Method::POST,
        "/api/projects",
        Some("https://evil.example"),
        create("forged"),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // Login and logout are not covered by a bearer header either.
    let login = Request::post("/api/auth/login")
        .header("host", "lima.lan:6767")
        .header("origin", "https://evil.example")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "username": "mike", "password": "test-user-password" }).to_string(),
        ))
        .unwrap();
    assert_eq!(app.anonymous(login).await.0, StatusCode::FORBIDDEN);
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM projects WHERE name IN ('forged', 'cookie')")
            .fetch_one(app.state.db.pool())
            .await
            .unwrap();
    assert_eq!(count, 1, "only the same-origin cookie write went through");
}

#[tokio::test]
async fn the_token_wins_over_a_cookie() {
    let app = TestApp::new().await;
    let viewer = make_token(&app, &app.user_cookie("vera", "viewer").await, "v")
        .await
        .0;
    // The admin's cookie beside a viewer's token: the viewer is who asks.
    let req = Request::post("/api/projects")
        .header("host", "lima.lan:6767")
        .header("cookie", app.admin_cookie())
        .header("authorization", format!("Bearer {viewer}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({ "name": "x" }).to_string()))
        .unwrap();
    assert_eq!(app.anonymous(req).await.0, StatusCode::FORBIDDEN);
    // An invalid token doesn't fall back to the cookie.
    let req = Request::get("/api/auth/me")
        .header("cookie", app.admin_cookie())
        .header("authorization", "Bearer lima_nope")
        .body(Body::empty())
        .unwrap();
    assert_eq!(app.anonymous(req).await.0, StatusCode::UNAUTHORIZED);
    // Other schemes are ignored: the cookie still works.
    let req = Request::get("/api/auth/me")
        .header("cookie", app.admin_cookie())
        .header("authorization", "Basic dXNlcjpwdw==")
        .body(Body::empty())
        .unwrap();
    assert_eq!(app.anonymous(req).await.0, StatusCode::OK);
}

#[tokio::test]
async fn tokens_are_managed_from_a_session_only() {
    let app = TestApp::new().await;
    let cookie = app.user_cookie("mike", "member").await;
    let (token, id) = make_token(&app, &cookie, "ext").await;
    for (method, uri, body) in [
        (Method::GET, "/api/tokens".to_string(), None),
        (
            Method::POST,
            "/api/tokens".to_string(),
            Some(json!({ "name": "child" })),
        ),
        (Method::DELETE, format!("/api/tokens/{id}"), None),
    ] {
        let (status, _, body) =
            bearer(&app, &token, method.clone(), &uri, Some(EXTENSION), body).await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (StatusCode::FORBIDDEN, Some("session_required")),
            "{method} {uri}"
        );
    }
    let admin = make_token(&app, &app.admin_cookie(), "admin").await.0;
    let user_id = app.user_id("mike").await;
    let (status, _, body) = bearer(
        &app,
        &admin,
        Method::GET,
        &format!("/api/users/{user_id}/tokens"),
        None,
        None,
    )
    .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("session_required"))
    );
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM api_tokens WHERE user_id = ?1")
        .bind(&user_id)
        .fetch_one(app.state.db.pool())
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn revoking_is_yours_or_an_admins() {
    let app = TestApp::new().await;
    let mike = app.user_cookie("mike", "member").await;
    let vera = app.user_cookie("vera", "viewer").await;
    let (mike_token, mike_id) = make_token(&app, &mike, "mike's").await;
    let (_, vera_id) = make_token(&app, &vera, "vera's").await;

    // Someone else's token looks like a token that isn't there.
    for target in [&vera_id, "nope"] {
        let (status, body) = app
            .request_as(
                &mike,
                Method::DELETE,
                &format!("/api/tokens/{target}"),
                None,
            )
            .await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (StatusCode::NOT_FOUND, Some("token_not_found"))
        );
    }
    // Listings are your own; the per-user listing is for admins.
    let (_, list) = app
        .request_as(&mike, Method::GET, "/api/tokens", None)
        .await;
    assert_eq!(list["items"][0]["name"], "mike's");
    let vera_user = app.user_id("vera").await;
    assert_eq!(
        app.request_as(
            &mike,
            Method::GET,
            &format!("/api/users/{vera_user}/tokens"),
            None
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        app.get(&format!("/api/users/{vera_user}/tokens")).await["items"][0]["name"],
        "vera's"
    );
    assert_eq!(
        app.request(Method::GET, "/api/users/nope/tokens", None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    // An admin revokes any token; theirs stops working.
    assert_eq!(
        app.request(Method::DELETE, &format!("/api/tokens/{mike_id}"), None)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        bearer(&app, &mike_token, Method::GET, "/api/auth/me", None, None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        app.request_as(
            &vera,
            Method::DELETE,
            &format!("/api/tokens/{vera_id}"),
            None
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        app.request_as(
            &vera,
            Method::DELETE,
            &format!("/api/tokens/{vera_id}"),
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn using_a_token_records_when_and_leaves_no_trace_of_it() {
    let app = TestApp::new().await;
    let cookie = app.user_cookie("mike", "member").await;
    let (token, id) = make_token(&app, &cookie, "ext").await;
    let used = || async {
        app.request_as(&cookie, Method::GET, "/api/tokens", None)
            .await
            .1["items"][0]["last_used_at"]
            .clone()
    };
    assert_eq!(used().await, Value::Null);
    bearer(&app, &token, Method::GET, "/api/auth/me", None, None).await;
    let first = used().await;
    assert!(first.is_string());
    // A second use within minutes doesn't write again.
    bearer(&app, &token, Method::GET, "/api/auth/me", None, None).await;
    assert_eq!(used().await, first);

    // No response header or body of a token call repeats the token, and it sets no cookie.
    let (status, headers, body) = bearer(
        &app,
        &token,
        Method::GET,
        "/api/auth/me",
        Some(EXTENSION),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers.get("set-cookie").is_none());
    assert!(!format!("{headers:?}{body}").contains(&token));
    let (_, headers, body) =
        bearer(&app, &token, Method::GET, "/api/projects/nope", None, None).await;
    assert!(!format!("{headers:?}{body}").contains(&token));
    // Nor does any table: sessions, users and the token row hold only hashes.
    for table in ["sessions", "users", "api_tokens"] {
        let rows: Vec<sqlx::sqlite::SqliteRow> = sqlx::query(&format!("SELECT * FROM {table}"))
            .fetch_all(app.state.db.pool())
            .await
            .unwrap();
        for row in rows {
            let text = format!(
                "{:?}",
                sqlx::Row::columns(&row)
                    .iter()
                    .map(
                        |c| sqlx::Row::try_get::<String, _>(&row, sqlx::Column::name(c))
                            .unwrap_or_default()
                    )
                    .collect::<Vec<_>>()
            );
            assert!(!text.contains(&token), "{table}");
        }
    }
    let _ = id;
}

#[tokio::test]
async fn a_forced_password_change_applies_to_tokens_too() {
    let app = TestApp::new().await;
    let cookie = app.user_cookie("mike", "member").await;
    let (token, _) = make_token(&app, &cookie, "ext").await;
    sqlx::query("UPDATE users SET must_change_password = 1 WHERE username = 'mike'")
        .execute(app.state.db.pool())
        .await
        .unwrap();
    let (status, _, body) = bearer(&app, &token, Method::GET, "/api/projects", None, None).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("password_change_required"))
    );
    // `me` still answers, so a client can say what to do.
    let (status, _, body) = bearer(&app, &token, Method::GET, "/api/auth/me", None, None).await;
    assert_eq!(
        (status, body["must_change_password"].clone()),
        (StatusCode::OK, json!(true))
    );
}

#[tokio::test]
async fn health_says_accounts_are_required_and_tokens_work() {
    let app = TestApp::new().await;
    let (status, _, bytes) = app
        .anonymous(Request::get("/api/health").body(Body::empty()).unwrap())
        .await;
    assert_eq!(status, StatusCode::OK);
    let health: Value = serde_json::from_slice(&bytes).unwrap();
    let features: Vec<&str> = health["features"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for needed in [
        "auth_required",
        "api_tokens",
        "import_lookup",
        "bambu_token_header",
        "printables_token_header",
    ] {
        assert!(features.contains(&needed), "{needed} in {features:?}");
    }
    // And a bearer header on the open health route changes nothing.
    assert_eq!(
        bearer(
            &app,
            "lima_whatever",
            Method::GET,
            "/api/health",
            None,
            None
        )
        .await
        .0,
        StatusCode::OK
    );
}
