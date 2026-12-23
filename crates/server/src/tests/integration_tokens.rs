//! Integration tokens belong to a user: syncs use the collection owner's, and nobody else's.

use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use lima_db::queries::collection_sources::{self as db, SourceRow};
use serde_json::{Value, json};

use super::TestApp;
use crate::collection_sync::{BAMBU_TOKEN, scheduled_tokens};
use crate::routes::bambu;
use crate::routes::integrations::{PRINTABLES_TOKEN, THINGIVERSE_TOKEN};

const T: &str = "2026-01-01T00:00:00Z";

struct World {
    app: TestApp,
    ana: String,
    ada: String,
    ana_id: String,
    ben_id: String,
    ada_id: String,
}

impl World {
    async fn new() -> Self {
        let app = TestApp::new().await;
        app.user_cookie("ben", "member").await;
        Self {
            ana: app.user_cookie("ana", "member").await,
            ada: app.user_cookie("ada", "admin").await,
            ana_id: app.user_id("ana").await,
            ben_id: app.user_id("ben").await,
            ada_id: app.user_id("ada").await,
            app,
        }
    }

    async fn call(
        &self,
        cookie: &str,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.app.request_as(cookie, method, uri, body).await
    }

    /// A shared collection of ana's, imported from a site.
    async fn source(&self, source: &str, keep_in_sync: bool) -> SourceRow {
        let (status, made) = self
            .call(
                &self.ana,
                Method::POST,
                "/api/collections",
                Some(json!({ "name": format!("From {source}") })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{made}");
        let row = SourceRow {
            id: uuid::Uuid::new_v4().to_string(),
            collection_id: made["id"].as_str().unwrap().into(),
            source: source.into(),
            source_id: "1".into(),
            url: format!("https://example.com/collections/{source}"),
            keep_in_sync,
            last_synced_at: None,
            last_error: None,
            created_at: T.into(),
        };
        db::create(self.app.state.db.pool(), &row).await.unwrap();
        row
    }

    async fn store(&self, user_id: &str, token: &str) {
        db::set_token(self.app.state.db.pool(), user_id, BAMBU_TOKEN, token, T)
            .await
            .unwrap();
    }

    async fn stored(&self, user_id: &str) -> Option<String> {
        self.stored_as(user_id, BAMBU_TOKEN).await
    }

    async fn store_as(&self, user_id: &str, name: &str, token: &str) {
        db::set_token(self.app.state.db.pool(), user_id, name, token, T)
            .await
            .unwrap();
    }

    async fn stored_as(&self, user_id: &str, name: &str) -> Option<String> {
        db::token(self.app.state.db.pool(), user_id, name)
            .await
            .unwrap()
    }

    async fn has_login(&self, cookie: &str, collection_id: &str) -> bool {
        let (status, body) = self
            .call(
                cookie,
                Method::GET,
                &format!("/api/collections/{collection_id}/source"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["has_login"].as_bool().unwrap()
    }
}

fn header(name: &'static str, value: &str) -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert(name, HeaderValue::from_str(value).unwrap());
    h
}

#[tokio::test]
async fn tokens_are_kept_per_user() {
    let w = World::new().await;
    w.store(&w.ana_id, "anas").await;
    w.store(&w.ben_id, "bens").await;
    assert_eq!(w.stored(&w.ana_id).await.as_deref(), Some("anas"));
    assert_eq!(w.stored(&w.ben_id).await.as_deref(), Some("bens"));
    assert_eq!(w.stored(&w.ada_id).await, None);

    w.store(&w.ana_id, "anas-new").await;
    assert_eq!(w.stored(&w.ana_id).await.as_deref(), Some("anas-new"));
    assert_eq!(w.stored(&w.ben_id).await.as_deref(), Some("bens"));
}

#[tokio::test]
async fn a_request_goes_by_its_own_token_then_the_users_stored_one() {
    let w = World::new().await;
    w.store(&w.ana_id, "anas").await;
    let none = HeaderMap::new();
    let sent = header("x-bambu-token", "from-the-extension");

    let state = &w.app.state;
    assert_eq!(
        bambu::request_token(state, &w.ana_id, &sent)
            .await
            .as_deref(),
        Some("from-the-extension")
    );
    assert_eq!(
        bambu::request_token(state, &w.ana_id, &none)
            .await
            .as_deref(),
        Some("anas")
    );
    assert_eq!(
        bambu::request_token(state, &w.ben_id, &none).await,
        None,
        "ana's login is not ben's"
    );
}

#[tokio::test]
async fn a_rejected_token_is_forgotten_unless_the_user_has_saved_a_newer_one() {
    let w = World::new().await;
    w.store(&w.ana_id, "old").await;
    w.store(&w.ben_id, "bens").await;

    bambu::forget_rejected(&w.app.state, &w.ana_id, "old").await;
    assert_eq!(w.stored(&w.ana_id).await, None);
    assert_eq!(w.stored(&w.ben_id).await.as_deref(), Some("bens"));

    w.store(&w.ana_id, "newer").await;
    bambu::forget_rejected(&w.app.state, &w.ana_id, "old").await;
    assert_eq!(w.stored(&w.ana_id).await.as_deref(), Some("newer"));
}

#[tokio::test]
async fn logging_out_drops_only_your_stored_token() {
    let w = World::new().await;
    w.store(&w.ana_id, "anas").await;
    w.store(&w.ben_id, "bens").await;

    let (status, _) = w
        .call(&w.ana, Method::POST, "/api/integrations/bambu/logout", None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    assert_eq!(w.stored(&w.ana_id).await, None);
    assert_eq!(w.stored(&w.ben_id).await.as_deref(), Some("bens"));
}

#[tokio::test]
async fn has_login_follows_the_collections_owner() {
    let w = World::new().await;
    let s = w.source("makerworld", true).await;
    assert!(!w.has_login(&w.ana, &s.collection_id).await);

    // Someone else's login doesn't make the collection's syncs work, even an admin's.
    w.store(&w.ada_id, "adas").await;
    assert!(!w.has_login(&w.ana, &s.collection_id).await);
    assert!(!w.has_login(&w.ada, &s.collection_id).await);

    w.store(&w.ana_id, "anas").await;
    assert!(w.has_login(&w.ana, &s.collection_id).await);
    assert!(
        w.has_login(&w.ada, &s.collection_id).await,
        "admin sees the owner's"
    );

    let other = w.source("printables", true).await;
    assert!(
        w.has_login(&w.ana, &other.collection_id).await,
        "only MakerWorld needs one"
    );
}

#[tokio::test]
async fn an_admin_turning_sync_on_leaves_the_owners_login_alone() {
    let w = World::new().await;
    let s = w.source("makerworld", false).await;
    let uri = format!("/api/collections/{}/source", s.collection_id);
    let on = Some(json!({ "keep_in_sync": true }));

    // The owner needs a login to turn it on.
    let (status, body) = w.call(&w.ana, Method::PATCH, &uri, on.clone()).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("bambu_login_required"))
    );

    // An admin doesn't: the owner's login is the one that counts, and they have none yet.
    let (status, body) = w.call(&w.ada, Method::PATCH, &uri, on).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["keep_in_sync"], json!(true));
    assert_eq!(body["has_login"], json!(false));
    assert_eq!(w.stored(&w.ada_id).await, None);
    assert_eq!(w.stored(&w.ana_id).await, None);
}

/// What a scheduled run of `s` would go by: its Bambu and Printables tokens, or `None` when skipped.
async fn scheduled(w: &World, s: &SourceRow) -> Option<(Option<String>, Option<String>)> {
    scheduled_tokens(&w.app.state, s)
        .await
        .map(|t| (t.bambu, t.printables))
}

#[tokio::test]
async fn scheduled_syncs_use_the_owners_token() {
    let w = World::new().await;
    let mw = w.source("makerworld", true).await;

    assert_eq!(
        scheduled(&w, &mw).await,
        Some((None, None)),
        "an owner with no login still runs"
    );

    w.store(&w.ben_id, "bens").await;
    w.store(&w.ada_id, "adas").await;
    assert_eq!(scheduled(&w, &mw).await, Some((None, None)));

    w.store(&w.ana_id, "anas").await;
    assert_eq!(scheduled(&w, &mw).await, Some((Some("anas".into()), None)));

    let printables = w.source("printables", true).await;
    assert_eq!(
        scheduled(&w, &printables).await,
        Some((None, None)),
        "only MakerWorld takes the Bambu token"
    );
    w.store_as(&w.ana_id, PRINTABLES_TOKEN, "anas-printables")
        .await;
    assert_eq!(
        scheduled(&w, &printables).await,
        Some((None, Some("anas-printables".into())))
    );
}

#[tokio::test]
async fn scheduled_syncs_skip_a_disabled_owner_until_they_are_back() {
    let w = World::new().await;
    let mw = w.source("makerworld", true).await;
    w.store(&w.ana_id, "anas").await;
    let state = &w.app.state;

    let set = |disabled: bool| {
        let (pool, id) = (state.db.pool().clone(), w.ana_id.clone());
        async move {
            sqlx::query("UPDATE users SET disabled = ?1 WHERE id = ?2")
                .bind(disabled)
                .bind(id)
                .execute(&pool)
                .await
                .unwrap();
        }
    };
    set(true).await;
    assert_eq!(scheduled(&w, &mw).await, None);

    set(false).await;
    assert_eq!(scheduled(&w, &mw).await, Some((Some("anas".into()), None)));
}

fn expired_jwt() -> String {
    use base64::Engine;
    let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(br#"{"exp":1600000000}"#);
    format!("eyJhbGciOiJIUzI1NiJ9.{payload}.sig")
}

#[tokio::test]
async fn the_profile_lists_which_tokens_are_kept_and_never_their_values() {
    let w = World::new().await;
    let (status, none) = w.call(&w.ana, Method::GET, "/api/integrations", None).await;
    assert_eq!(status, StatusCode::OK);
    for provider in ["bambu", "thingiverse", "printables"] {
        assert_eq!(none[provider]["configured"], json!(false), "{provider}");
    }

    w.store_as(&w.ana_id, PRINTABLES_TOKEN, "printables-secret-token")
        .await;
    w.store(&w.ben_id, "bens").await;
    let (_, mine) = w.call(&w.ana, Method::GET, "/api/integrations", None).await;
    assert_eq!(mine["printables"]["configured"], json!(true));
    assert_eq!(mine["printables"]["hint"], json!("oken"));
    assert_eq!(
        mine["bambu"]["configured"],
        json!(false),
        "ben's isn't ana's"
    );
    assert!(
        !mine.to_string().contains("printables-secret-token"),
        "{mine}"
    );
}

#[tokio::test]
async fn a_printables_token_is_saved_for_the_caller_only() {
    let w = World::new().await;
    let uri = "/api/integrations/printables/token";

    let (status, saved) = w
        .call(
            &w.ana,
            Method::PUT,
            uri,
            Some(json!({ "token": "  Bearer printables-token-1234 " })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["configured"], json!(true));
    assert_eq!(
        w.stored_as(&w.ana_id, PRINTABLES_TOKEN).await.as_deref(),
        Some("printables-token-1234")
    );
    assert_eq!(w.stored_as(&w.ben_id, PRINTABLES_TOKEN).await, None);

    for (token, code) in [
        ("has a space", "invalid_token"),
        ("", "invalid_token"),
        (expired_jwt().as_str(), "printables_token_expired"),
    ] {
        let (status, body) = w
            .call(&w.ana, Method::PUT, uri, Some(json!({ "token": token })))
            .await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (StatusCode::BAD_REQUEST, Some(code)),
            "{token:?}"
        );
    }
    assert_eq!(
        w.stored_as(&w.ana_id, PRINTABLES_TOKEN).await.as_deref(),
        Some("printables-token-1234"),
        "a refused token leaves the saved one alone"
    );

    let (status, _) = w.call(&w.ana, Method::DELETE, uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(w.stored_as(&w.ana_id, PRINTABLES_TOKEN).await, None);
}

#[tokio::test]
async fn removing_a_token_removes_only_yours() {
    let w = World::new().await;
    for (provider, name) in [("thingiverse", THINGIVERSE_TOKEN), ("bambu", BAMBU_TOKEN)] {
        w.store_as(&w.ana_id, name, "anas").await;
        w.store_as(&w.ben_id, name, "bens").await;
        let (status, _) = w
            .call(
                &w.ana,
                Method::DELETE,
                &format!("/api/integrations/{provider}/token"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{provider}");
        assert_eq!(w.stored_as(&w.ana_id, name).await, None, "{provider}");
        assert_eq!(
            w.stored_as(&w.ben_id, name).await.as_deref(),
            Some("bens"),
            "{provider}"
        );
    }
}

#[tokio::test]
async fn a_thingiverse_token_must_look_like_one() {
    let w = World::new().await;
    let (status, body) = w
        .call(
            &w.ana,
            Method::PUT,
            "/api/integrations/thingiverse/token",
            Some(json!({ "token": "no good" })),
        )
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("invalid_token"))
    );
    assert_eq!(w.stored_as(&w.ana_id, THINGIVERSE_TOKEN).await, None);
}

#[tokio::test]
async fn saving_a_bambu_login_needs_one_in_this_browser() {
    let w = World::new().await;
    let (status, body) = w
        .call(&w.ana, Method::POST, "/api/integrations/bambu/save", None)
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("bambu_login_required"))
    );
    assert_eq!(w.stored(&w.ana_id).await, None);
}

#[tokio::test]
async fn the_bambu_status_counts_the_login_kept_for_you() {
    let mut w = World::new().await;
    // Bambu is unreachable, so a login that exists counts as working.
    w.app.state.http = lima_importers::HttpClient::builder()
        .resolve("api.bambulab.com", "127.0.0.1:1".parse().unwrap())
        .build()
        .unwrap();
    w.app.router = crate::app::router(w.app.state.clone());
    w.store(&w.ana_id, "anas").await;
    w.store(&w.ben_id, "bens").await;

    let uri = "/api/integrations/bambu/status";
    let (status, body) = w.call(&w.ana, Method::GET, uri, None).await;
    assert_eq!(
        (status, &body["logged_in"]),
        (StatusCode::OK, &json!(true)),
        "ana has no Bambu cookie, only a saved login"
    );
    let (_, body) = w.call(&w.ada, Method::GET, uri, None).await;
    assert_eq!(
        body["logged_in"], false,
        "other people's logins don't count"
    );
    assert_eq!(w.stored(&w.ana_id).await.as_deref(), Some("anas"));
}

#[tokio::test]
async fn thingiverse_needs_your_own_token_not_the_servers() {
    let w = World::new().await;
    w.store_as(&w.ben_id, THINGIVERSE_TOKEN, "bens").await;

    for uri in ["/api/imports/preview", "/api/imports"] {
        let (status, body) = w
            .call(
                &w.ana,
                Method::POST,
                uri,
                Some(json!({ "url": "https://www.thingiverse.com/thing:9001", "file_ids": [] })),
            )
            .await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (
                StatusCode::PRECONDITION_FAILED,
                Some("thingiverse_token_missing")
            ),
            "{uri}: ben's token is not ana's"
        );
        assert!(
            body["error"]["message"]
                .as_str()
                .unwrap()
                .contains("Profile"),
            "{body}"
        );
    }
}
