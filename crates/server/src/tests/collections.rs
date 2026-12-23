//! Collections belong to a user: favourites are per user, private collections are invisible
//! to everyone else, and only an owner or an admin can change one.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use super::{TestApp, names, stl};
use crate::collection_sync;
use lima_db::queries::collection_sources::SourceRow;

const GET: Method = Method::GET;
const POST: Method = Method::POST;
const PATCH: Method = Method::PATCH;
const PUT: Method = Method::PUT;
const DELETE: Method = Method::DELETE;

struct World {
    app: TestApp,
    ana: String,
    ben: String,
    vera: String,
    /// A second admin, besides the seeded `admin` the app's own requests use.
    ada: String,
}

impl World {
    async fn new() -> Self {
        let app = TestApp::new().await;
        Self {
            ana: app.user_cookie("ana", "member").await,
            ben: app.user_cookie("ben", "member").await,
            vera: app.user_cookie("vera", "viewer").await,
            ada: app.user_cookie("ada", "admin").await,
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

    async fn ok(&self, cookie: &str, method: Method, uri: &str, body: Option<Value>) -> Value {
        let (status, json) = self.call(cookie, method.clone(), uri, body).await;
        assert!(status.is_success(), "{method} {uri}: {status} {json}");
        json
    }

    /// Creates a collection as that user and returns its id.
    async fn collection(&self, cookie: &str, name: &str, visibility: &str) -> String {
        self.ok(
            cookie,
            POST,
            "/api/collections",
            Some(json!({ "name": name, "visibility": visibility })),
        )
        .await["id"]
            .as_str()
            .unwrap()
            .to_string()
    }

    async fn add(&self, cookie: &str, collection: &str, project: &str) {
        let (status, body) = self
            .call(
                cookie,
                POST,
                &format!("/api/collections/{collection}/projects"),
                Some(json!({ "project_id": project })),
            )
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    }

    async fn collection_names(&self, cookie: &str) -> Vec<String> {
        let list = self.ok(cookie, GET, "/api/collections", None).await;
        list["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["name"].as_str().unwrap().to_string())
            .collect()
    }

    async fn project_names(&self, cookie: &str, query: &str) -> Vec<String> {
        let mut names = names(
            &self
                .ok(
                    cookie,
                    GET,
                    &format!(
                        "/api/projects?query={}",
                        query.replace(' ', "%20").replace('#', "%23")
                    ),
                    None,
                )
                .await,
        );
        names.sort();
        names
    }

    /// The collection chips and the favourite flag of a project, as this user sees them.
    async fn chips(&self, cookie: &str, project: &str) -> (Vec<String>, bool) {
        let p = self
            .ok(cookie, GET, &format!("/api/projects/{project}"), None)
            .await;
        (
            p["collections"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c["name"].as_str().unwrap().to_string())
                .collect(),
            p["is_favourite"].as_bool().unwrap(),
        )
    }
}

#[tokio::test]
async fn favourites_are_per_user() {
    let w = World::new().await;
    let (p1, p2) = (w.app.project("one").await, w.app.project("two").await);

    // Every role has its own Favourites, including viewers.
    for who in [&w.ana, &w.ben, &w.vera, &w.ada] {
        assert_eq!(
            w.collection_names(who)
                .await
                .iter()
                .filter(|n| *n == "Favourites")
                .count(),
            1
        );
    }
    assert_eq!(
        w.call(&w.ana, PUT, &format!("/api/projects/{p1}/favourite"), None)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        w.call(&w.vera, PUT, &format!("/api/projects/{p2}/favourite"), None)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    let (status, _) = w
        .call(
            &w.ben,
            POST,
            "/api/projects/bulk",
            Some(json!({ "project_ids": [p1, p2], "action": "favourite" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        w.call(
            &w.ben,
            DELETE,
            &format!("/api/projects/{p1}/favourite"),
            None
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );

    assert!(w.chips(&w.ana, &p1).await.1);
    assert!(!w.chips(&w.ana, &p2).await.1);
    assert!(!w.chips(&w.ben, &p1).await.1);
    assert!(w.chips(&w.ben, &p2).await.1);
    assert!(w.chips(&w.vera, &p2).await.1);
    assert!(
        !w.chips(&w.ada, &p1).await.1,
        "an admin's favourites are their own too"
    );
    assert!(!w.chips(&w.ada, &p2).await.1);

    // The list's flag, `is:fav` and `in:favourites` all mean the caller's favourites.
    for (who, expected) in [
        (&w.ana, vec!["one"]),
        (&w.ben, vec!["two"]),
        (&w.vera, vec!["two"]),
        (&w.ada, vec![]),
    ] {
        assert_eq!(w.project_names(who, "is:fav").await, expected);
        assert_eq!(w.project_names(who, "in:favourites").await, expected);
        assert_eq!(w.project_names(who, "in:favorites").await, expected);
    }
    assert_eq!(w.project_names(&w.ana, "-is:fav").await, vec!["two"]);
    let list = w.ok(&w.ben, GET, "/api/projects", None).await;
    let flags: Vec<(String, bool)> = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["name"].as_str().unwrap().into(),
                p["is_favourite"].as_bool().unwrap(),
            )
        })
        .collect();
    assert!(
        flags.contains(&("two".into(), true)) && flags.contains(&("one".into(), false)),
        "{flags:?}"
    );
    let ids = w
        .ok(&w.ana, GET, "/api/projects/ids?query=is:fav", None)
        .await;
    assert_eq!(ids["ids"], json!([p1]));

    // The favourites collection itself: each user lists only their own, with their own count.
    let favourites = |who: &String| {
        let who = who.clone();
        let w = &w;
        async move {
            let list = w.ok(&who, GET, "/api/collections", None).await;
            let mine: Vec<Value> = list["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|c| c["is_favourites"] == true)
                .cloned()
                .collect();
            assert_eq!(mine.len(), 1);
            mine[0].clone()
        }
    };
    let (ana_fav, ben_fav) = (favourites(&w.ana).await, favourites(&w.ben).await);
    assert_ne!(ana_fav["id"], ben_fav["id"]);
    assert_eq!(
        (
            ana_fav["project_count"].as_i64(),
            ana_fav["owner"].as_str(),
            ana_fav["visibility"].as_str()
        ),
        (Some(1), Some("ana"), Some("private"))
    );
    // Nobody can open someone else's favourites, not even an admin.
    for who in [&w.ben, &w.vera, &w.ada] {
        assert_eq!(
            w.call(
                who,
                GET,
                &format!("/api/collections/{}", ana_fav["id"].as_str().unwrap()),
                None
            )
            .await
            .0,
            StatusCode::NOT_FOUND
        );
    }
    let (status, _) = w
        .call(
            &w.ada,
            PATCH,
            &format!("/api/collections/{}", ana_fav["id"].as_str().unwrap()),
            Some(json!({ "description": "mine now" })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

async fn count(w: &World, user: &str) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM collections c JOIN users u ON u.id = c.owner_id WHERE u.username = ?1 AND c.system_key = 'favourites'")
        .bind(user)
        .fetch_one(w.app.state.db.pool())
        .await
        .unwrap()
}

#[tokio::test]
async fn new_users_get_favourites_and_startup_fills_in_the_rest() {
    let w = World::new().await;
    let pool = w.app.state.db.pool();
    let created = w
        .ok(
            &w.app_admin(),
            POST,
            "/api/users",
            Some(json!({ "username": "newbie", "role": "member" })),
        )
        .await;
    assert!(created["temporary_password"].is_string());
    assert_eq!(count(&w, "newbie").await, 1, "created with the user");
    assert_eq!(count(&w, "admin").await, 1, "the seeded admin too");

    // A database that has users without favourites (an older one): startup creates them.
    sqlx::query("DELETE FROM collections WHERE system_key = 'favourites'")
        .execute(pool)
        .await
        .unwrap();
    lima_db::queries::collections::ensure_all_favourites(pool, &crate::backups::now())
        .await
        .unwrap();
    for user in ["admin", "ana", "ben", "vera", "ada", "newbie"] {
        assert_eq!(count(&w, user).await, 1, "{user}");
    }
    // And a star works even when the collection is missing.
    let p = w.app.project("one").await;
    sqlx::query("DELETE FROM collections WHERE system_key = 'favourites'")
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(
        w.call(&w.ana, PUT, &format!("/api/projects/{p}/favourite"), None)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert!(w.chips(&w.ana, &p).await.1);
}

impl World {
    /// The seeded admin's session, as the app uses for its own requests.
    fn app_admin(&self) -> String {
        self.app.admin_cookie()
    }
}

/// What the other users can see of ana's private collection `Secret` (holding `one`), through
/// every endpoint that mentions collections.
#[tokio::test]
async fn private_collections_never_leak() {
    let w = World::new().await;
    for (dir, file) in [
        ("one", "a.stl"),
        ("two", "b.stl"),
        ("copy-a", "same.stl"),
        ("copy-b", "same.stl"),
    ] {
        w.app.write(&format!("{dir}/{file}"), &stl());
    }
    w.app.sync("incremental").await;
    let (one, two, copy_a, copy_b) = (
        w.app.project_in("one").await,
        w.app.project_in("two").await,
        w.app.project_in("copy-a").await,
        w.app.project_in("copy-b").await,
    );
    let secret = w.collection(&w.ana, "Secret", "private").await;
    let open = w.collection(&w.ana, "Open", "shared").await;
    w.add(&w.ana, &secret, &one).await;
    w.add(&w.ana, &secret, &copy_a).await;
    w.add(&w.ana, &open, &two).await;

    for (who, label) in [(&w.ben, "member"), (&w.vera, "viewer")] {
        // Lists, detail and counts.
        assert_eq!(
            w.collection_names(who).await,
            vec!["Favourites", "Open"],
            "{label}"
        );
        let list = w.ok(who, GET, "/api/collections", None).await;
        assert!(
            !list.to_string().contains("Secret") && !list.to_string().contains(&secret),
            "{label}: {list}"
        );
        let (status, body) = w
            .call(who, GET, &format!("/api/collections/{secret}"), None)
            .await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (StatusCode::NOT_FOUND, Some("collection_not_found")),
            "{label}"
        );
        let open_detail = w
            .ok(who, GET, &format!("/api/collections/{open}"), None)
            .await;
        assert_eq!(
            (
                open_detail["project_count"].as_i64(),
                names(&json!({ "items": open_detail["projects"] }))
            ),
            (Some(1), vec!["two".to_string()]),
            "{label}"
        );

        // Project summary and detail.
        assert_eq!(w.chips(who, &one).await, (vec![], false), "{label}");
        assert_eq!(
            w.chips(who, &two).await,
            (vec!["Open".to_string()], false),
            "{label}"
        );
        let all = w.ok(who, GET, "/api/projects", None).await;
        for p in all["items"].as_array().unwrap() {
            if p["name"] == "one" || p["name"] == "copy-a" {
                assert!(
                    p["collections"].as_array().unwrap().is_empty(),
                    "{label}: {p}"
                );
            }
        }
        assert!(!all.to_string().contains("Secret"), "{label}");

        // Search: a collection filter can't find or exclude by a collection that isn't theirs.
        for query in ["in:secret", "col:Secret", "collection:secret"] {
            assert!(
                w.project_names(who, query).await.is_empty(),
                "{label}: {query}"
            );
            assert_eq!(
                w.ok(who, GET, &format!("/api/projects/ids?query={query}"), None)
                    .await["ids"],
                json!([]),
                "{label}: {query}"
            );
        }
        assert_eq!(
            w.project_names(who, "-in:secret").await.len(),
            4,
            "{label}: nothing is excluded"
        );
        assert_eq!(
            w.project_names(who, "in:open").await,
            vec!["two"],
            "{label}"
        );

        // Changing it, in every way (viewers are turned away before the collection is looked at).
        if label == "member" {
            let items = [
                (
                    PATCH,
                    format!("/api/collections/{secret}"),
                    Some(json!({ "name": "mine" })),
                ),
                (DELETE, format!("/api/collections/{secret}"), None),
                (
                    POST,
                    format!("/api/collections/{secret}/projects"),
                    Some(json!({ "project_id": two })),
                ),
                (
                    DELETE,
                    format!("/api/collections/{secret}/projects/{one}"),
                    None,
                ),
                (GET, format!("/api/collections/{secret}/source"), None),
                (
                    PATCH,
                    format!("/api/collections/{secret}/source"),
                    Some(json!({ "keep_in_sync": false })),
                ),
                (POST, format!("/api/collections/{secret}/source/sync"), None),
            ];
            for (method, uri, body) in items {
                let (status, body) = w.call(who, method.clone(), &uri, body).await;
                assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}: {body}");
            }
            for action in [
                json!({ "action": "add_to_collection", "collection_id": secret }),
                json!({ "action": "remove_from_collection", "collection_id": secret }),
            ] {
                let mut body = json!({ "project_ids": [two] });
                body.as_object_mut()
                    .unwrap()
                    .extend(action.as_object().unwrap().clone());
                assert_eq!(
                    w.call(who, POST, "/api/projects/bulk", Some(body)).await.0,
                    StatusCode::NOT_FOUND,
                    "bulk"
                );
            }
        }

        // Duplicates: the group lists projects with their chips as the caller sees them.
        if label == "member" {
            let dups = w.ok(who, GET, "/api/duplicates", None).await;
            assert!(!dups.to_string().contains("Secret"), "{dups}");
        }
    }
    let dups = w.ok(&w.ana, GET, "/api/duplicates", None).await;
    assert!(
        dups.to_string().contains("Secret"),
        "the owner sees it: {dups}"
    );
    let before = w
        .ok(&w.ana, GET, &format!("/api/collections/{secret}"), None)
        .await;
    assert_eq!(
        before["project_count"], 2,
        "untouched by the attempts above"
    );
    assert_eq!(before["name"], "Secret");

    // The owner and admins see it. An admin sees it listed with its owner.
    let admin_list = w.ok(&w.ada, GET, "/api/collections", None).await;
    let seen = admin_list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == secret.as_str())
        .expect("admins see every collection");
    assert_eq!(
        (
            seen["owner"].as_str(),
            seen["visibility"].as_str(),
            seen["can_edit"].as_bool()
        ),
        (Some("ana"), Some("private"), Some(true))
    );
    assert_eq!(w.chips(&w.ada, &one).await.0, vec!["Secret"]);
    assert_eq!(
        w.project_names(&w.ada, "in:secret").await,
        vec!["copy-a", "one"]
    );
    assert_eq!(
        w.call(&w.ada, GET, &format!("/api/collections/{secret}"), None)
            .await
            .0,
        StatusCode::OK
    );

    // Switching visibility is what opens it up, and closes it again.
    w.ok(
        &w.ana,
        PATCH,
        &format!("/api/collections/{secret}"),
        Some(json!({ "visibility": "shared" })),
    )
    .await;
    assert_eq!(
        w.call(&w.ben, GET, &format!("/api/collections/{secret}"), None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(w.chips(&w.ben, &one).await.0, vec!["Secret"]);
    assert_eq!(
        w.project_names(&w.ben, "in:secret").await,
        vec!["copy-a", "one"]
    );
    w.ok(
        &w.ana,
        PATCH,
        &format!("/api/collections/{secret}"),
        Some(json!({ "visibility": "private" })),
    )
    .await;
    assert_eq!(
        w.call(&w.ben, GET, &format!("/api/collections/{secret}"), None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let _ = copy_b;
}

#[tokio::test]
async fn trash_restore_puts_projects_back_in_their_owners_collections() {
    let w = World::new().await;
    w.app.write("one/a.stl", &stl());
    w.app.write("two/b.stl", &stl());
    w.app.sync("incremental").await;
    let one = w.app.project_in("one").await;
    let secret = w.collection(&w.ana, "Secret", "private").await;
    let open = w.collection(&w.ana, "Open", "shared").await;
    let bens = w.collection(&w.ben, "Bens", "private").await;
    for c in [&secret, &open] {
        w.add(&w.ana, c, &one).await;
    }
    w.add(&w.ben, &bens, &one).await;
    assert_eq!(
        w.call(&w.ana, PUT, &format!("/api/projects/{one}/favourite"), None)
            .await
            .0,
        StatusCode::NO_CONTENT
    );

    // Ben deletes the project and restores it: it comes back in everyone's collections.
    let deleted = w
        .ok(&w.ben, DELETE, &format!("/api/projects/{one}"), None)
        .await;
    let restored = w
        .ok(
            &w.ben,
            POST,
            &format!(
                "/api/trash/{}/restore",
                deleted["trash_id"].as_str().unwrap()
            ),
            None,
        )
        .await;
    let one = restored["project_id"].as_str().unwrap().to_string();

    assert_eq!(
        w.chips(&w.ana, &one).await,
        (vec!["Open".to_string(), "Secret".to_string()], true)
    );
    assert_eq!(
        w.chips(&w.ben, &one).await,
        (vec!["Bens".to_string(), "Open".to_string()], false),
        "ben sees his own and the shared one, not ana's private or favourite"
    );
    assert_eq!(
        w.chips(&w.vera, &one).await,
        (vec!["Open".to_string()], false)
    );
    assert_eq!(
        w.project_names(&w.ben, "in:secret").await,
        Vec::<String>::new()
    );
    assert_eq!(w.project_names(&w.ana, "in:secret").await, vec!["one"]);
    assert_eq!(
        w.project_names(&w.ana, "in:bens").await,
        Vec::<String>::new()
    );
    assert_eq!(
        w.ok(&w.ana, GET, &format!("/api/collections/{secret}"), None)
            .await["project_count"],
        1
    );
}

#[tokio::test]
async fn only_the_owner_and_admins_change_a_collection() {
    let w = World::new().await;
    let (p1, p2) = (w.app.project("one").await, w.app.project("two").await);
    let shared = w.collection(&w.ana, "Shared", "shared").await;
    w.add(&w.ana, &shared, &p1).await;

    // Another member can read it...
    let detail = w
        .ok(&w.ben, GET, &format!("/api/collections/{shared}"), None)
        .await;
    assert_eq!(
        (
            detail["can_edit"].as_bool(),
            detail["owner"].as_str(),
            detail["visibility"].as_str()
        ),
        (Some(false), Some("ana"), Some("shared"))
    );
    assert_eq!(
        w.ok(&w.vera, GET, &format!("/api/collections/{shared}"), None)
            .await["can_edit"],
        json!(false)
    );
    assert_eq!(w.chips(&w.ben, &p1).await.0, vec!["Shared"]);
    // ...but not change it, in any way.
    let attempts = [
        (
            PATCH,
            format!("/api/collections/{shared}"),
            Some(json!({ "name": "Taken", "visibility": "private" })),
        ),
        (DELETE, format!("/api/collections/{shared}"), None),
        (
            POST,
            format!("/api/collections/{shared}/projects"),
            Some(json!({ "project_id": p2 })),
        ),
        (
            DELETE,
            format!("/api/collections/{shared}/projects/{p1}"),
            None,
        ),
    ];
    for (method, uri, body) in attempts {
        let (status, body) = w.call(&w.ben, method.clone(), &uri, body).await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (StatusCode::FORBIDDEN, Some("collection_forbidden")),
            "{method} {uri}"
        );
    }
    for action in ["add_to_collection", "remove_from_collection"] {
        let (status, body) = w
            .call(
                &w.ben,
                POST,
                "/api/projects/bulk",
                Some(json!({ "project_ids": [p1, p2], "action": action, "collection_id": shared })),
            )
            .await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (StatusCode::FORBIDDEN, Some("collection_forbidden")),
            "{action}"
        );
    }
    let same = w
        .ok(&w.ana, GET, &format!("/api/collections/{shared}"), None)
        .await;
    assert_eq!(
        (
            same["name"].as_str(),
            same["visibility"].as_str(),
            same["project_count"].as_i64()
        ),
        (Some("Shared"), Some("shared"), Some(1))
    );

    // Viewers can't create or change collections at all.
    assert_eq!(
        w.call(
            &w.vera,
            POST,
            "/api/collections",
            Some(json!({ "name": "Nope" }))
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        w.call(&w.vera, DELETE, &format!("/api/collections/{shared}"), None)
            .await
            .0,
        StatusCode::FORBIDDEN
    );

    // The owner can; so can an admin, on any collection (but not on someone's favourites).
    w.add(&w.ana, &shared, &p2).await;
    assert_eq!(
        w.call(
            &w.ana,
            DELETE,
            &format!("/api/collections/{shared}/projects/{p2}"),
            None
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    let mine = w.ok(&w.ana, GET, "/api/collections", None).await;
    assert_eq!(
        mine["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == shared.as_str())
            .unwrap()["can_edit"],
        json!(true)
    );
    w.add(&w.ada, &shared, &p2).await;
    assert_eq!(
        w.call(
            &w.ada,
            DELETE,
            &format!("/api/collections/{shared}/projects/{p2}"),
            None
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    let (status, body) = w
        .call(
            &w.ada,
            PATCH,
            &format!("/api/collections/{shared}"),
            Some(json!({ "name": "Renamed", "visibility": "private" })),
        )
        .await;
    assert_eq!(
        (
            status,
            body["name"].as_str(),
            body["visibility"].as_str(),
            body["owner"].as_str()
        ),
        (
            StatusCode::OK,
            Some("Renamed"),
            Some("private"),
            Some("ana")
        ),
        "{body}"
    );
    let (status, _) = w.call(&w.app.admin_cookie(), POST, "/api/projects/bulk", Some(json!({ "project_ids": [p2], "action": "add_to_collection", "collection_id": shared }))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        w.call(&w.ada, DELETE, &format!("/api/collections/{shared}"), None)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        w.call(&w.ana, GET, &format!("/api/collections/{shared}"), None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn names_are_unique_per_owner() {
    let w = World::new().await;
    let ana = w.collection(&w.ana, "Printed", "shared").await;
    let ben = w.collection(&w.ben, "Printed", "private").await;
    assert_ne!(ana, ben, "two users can both have a Printed");
    let (status, body) = w
        .call(
            &w.ana,
            POST,
            "/api/collections",
            Some(json!({ "name": "printed" })),
        )
        .await;
    assert_eq!(
        (
            status,
            body["error"]["code"].as_str(),
            body["error"]["details"]["collection_id"].as_str()
        ),
        (
            StatusCode::CONFLICT,
            Some("collection_name_taken"),
            Some(ana.as_str())
        ),
        "{body}"
    );
    let (status, _) = w
        .call(
            &w.ana,
            POST,
            "/api/collections",
            Some(json!({ "name": "Favourites" })),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "Favourites is taken for everyone"
    );

    // A rename only clashes with the owner's own collections, whoever asks.
    let other = w.collection(&w.ben, "Other", "private").await;
    let (status, _) = w
        .call(
            &w.ben,
            PATCH,
            &format!("/api/collections/{other}"),
            Some(json!({ "name": "Printed" })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let tidy = w.collection(&w.ana, "Tidy", "shared").await;
    assert_eq!(
        w.call(
            &w.ana,
            PATCH,
            &format!("/api/collections/{tidy}"),
            Some(json!({ "name": "Other" }))
        )
        .await
        .0,
        StatusCode::OK,
        "ben's Other is not ana's"
    );
    let (status, _) = w
        .call(
            &w.ada,
            PATCH,
            &format!("/api/collections/{tidy}"),
            Some(json!({ "name": "Printed" })),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "an admin renaming ana's collection meets ana's names"
    );

    // Two owners' collections can have the same name in a search: both match for an admin.
    let p = w.app.project("one").await;
    w.add(&w.ana, &ana, &p).await;
    w.add(&w.ben, &ben, &p).await;
    assert_eq!(w.chips(&w.ana, &p).await.0, vec!["Printed"]);
    assert_eq!(w.chips(&w.ben, &p).await.0, vec!["Printed", "Printed"]);
    assert_eq!(
        w.project_names(&w.vera, "in:printed").await,
        vec!["one"],
        "only ana's is visible to viewers"
    );
}

#[tokio::test]
async fn visibility_rules_for_favourites_and_bad_values() {
    let w = World::new().await;
    let list = w.ok(&w.ana, GET, "/api/collections", None).await;
    let fav = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["is_favourites"] == true)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let uri = format!("/api/collections/{fav}");
    for body in [
        json!({ "visibility": "shared" }),
        json!({ "name": "Starred" }),
    ] {
        let (status, body) = w.call(&w.ana, PATCH, &uri, Some(body)).await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (StatusCode::CONFLICT, Some("collection_protected")),
            "{body}"
        );
    }
    assert_eq!(
        w.call(&w.ana, DELETE, &uri, None).await.0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        w.call(
            &w.ana,
            PATCH,
            &uri,
            Some(json!({ "visibility": "private", "description": "stars" }))
        )
        .await
        .0,
        StatusCode::OK
    );
    let (status, _) = w
        .call(
            &w.ana,
            POST,
            "/api/collections",
            Some(json!({ "name": "X", "visibility": "secret" })),
        )
        .await;
    assert!(status.is_client_error(), "{status}");
    let made = w
        .ok(
            &w.ana,
            POST,
            "/api/collections",
            Some(json!({ "name": "Default" })),
        )
        .await;
    assert_eq!(made["visibility"], "shared", "shared unless asked");
    assert_eq!(made["owner"], "ana");
}

fn printables_source(collection_id: &str, source: &str, source_id: &str) -> SourceRow {
    SourceRow {
        id: uuid::Uuid::new_v4().to_string(),
        collection_id: collection_id.into(),
        source: source.into(),
        source_id: source_id.into(),
        url: format!("https://www.printables.com/@x/collections/{source_id}"),
        keep_in_sync: false,
        last_synced_at: None,
        last_error: None,
        created_at: "2026-01-01T00:00:00Z".into(),
    }
}

#[tokio::test]
async fn source_routes_are_for_the_owner_and_admins() {
    let w = World::new().await;
    let pool = w.app.state.db.pool();
    let shared = w.collection(&w.ana, "Imported", "shared").await;
    let private = w.collection(&w.ana, "Imported private", "private").await;
    lima_db::queries::collection_sources::create(
        pool,
        &printables_source(&shared, "printables", "1"),
    )
    .await
    .unwrap();
    lima_db::queries::collection_sources::create(
        pool,
        &printables_source(&private, "printables", "2"),
    )
    .await
    .unwrap();

    for (who, label) in [(&w.ana, "owner"), (&w.ada, "admin")] {
        let s = w
            .ok(who, GET, &format!("/api/collections/{shared}/source"), None)
            .await;
        assert_eq!(s["source"], "printables", "{label}");
        let s = w
            .ok(
                who,
                PATCH,
                &format!("/api/collections/{shared}/source"),
                Some(json!({ "keep_in_sync": false })),
            )
            .await;
        assert_eq!(s["keep_in_sync"], json!(false), "{label}");
        assert_eq!(
            w.call(
                who,
                GET,
                &format!("/api/collections/{private}/source"),
                None
            )
            .await
            .0,
            StatusCode::OK,
            "{label}"
        );
    }
    // Another member: 403 on a shared collection, 404 on a private one.
    for (method, suffix, body) in [
        (GET, "", None),
        (PATCH, "", Some(json!({ "keep_in_sync": true }))),
        (POST, "/sync", None),
    ] {
        let (status, body_json) = w
            .call(
                &w.ben,
                method.clone(),
                &format!("/api/collections/{shared}/source{suffix}"),
                body.clone(),
            )
            .await;
        assert_eq!(
            (status, body_json["error"]["code"].as_str()),
            (StatusCode::FORBIDDEN, Some("collection_forbidden")),
            "{method} {suffix}"
        );
        let (status, _) = w
            .call(
                &w.ben,
                method.clone(),
                &format!("/api/collections/{private}/source{suffix}"),
                body,
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {suffix}");
    }
    let s = w
        .ok(
            &w.ana,
            GET,
            &format!("/api/collections/{shared}/source"),
            None,
        )
        .await;
    assert_eq!(
        s["keep_in_sync"],
        json!(false),
        "ben's patch changed nothing"
    );
    assert!(
        w.app.state.collection_jobs.lock().unwrap().is_empty(),
        "ben started no sync"
    );

    // The import lookup only reports a linked collection to someone who can see it.
    let lookup = |who: String, id: &'static str| {
        let w = &w;
        async move {
            w.ok(
                &who,
                POST,
                "/api/imports/lookup",
                Some(
                    json!({ "urls": [format!("https://www.printables.com/@x/collections/{id}")] }),
                ),
            )
            .await["items"][0]["collection"]
                .clone()
        }
    };
    assert_eq!(lookup(w.ben.clone(), "1").await["id"], shared.as_str());
    assert!(
        lookup(w.ben.clone(), "2").await.is_null(),
        "ana's private import is not ben's to see"
    );
    assert_eq!(lookup(w.ana.clone(), "2").await["id"], private.as_str());
}

#[tokio::test]
async fn a_scheduled_sync_belongs_to_the_collection_owner() {
    let w = World::new().await;
    let pool = w.app.state.db.pool();
    let mine = w.collection(&w.ana, "Synced", "private").await;
    // An unknown source stops at once, so the run never reaches the network.
    let row = printables_source(&mine, "nowhere", "9");
    lima_db::queries::collection_sources::create(pool, &row)
        .await
        .unwrap();

    let job_id = collection_sync::start(
        &w.app.state,
        row,
        None,
        Default::default(),
        "scheduled",
        None,
    )
    .await;
    for _ in 0..100 {
        if collection_sync::job(&w.app.state, &job_id).is_some_and(|j| j.status != "running") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let job = collection_sync::job(&w.app.state, &job_id).unwrap();
    assert_eq!(job.status, "failed", "{job:?}");
    assert_eq!(
        job.owner_id.as_deref(),
        Some(w.app.user_id("ana").await.as_str())
    );

    // So the owner and admins can follow it; nobody else.
    assert_eq!(
        w.call(
            &w.ana,
            GET,
            &format!("/api/imports/collections/{job_id}"),
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        w.call(
            &w.ada,
            GET,
            &format!("/api/imports/collections/{job_id}"),
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        w.call(
            &w.ben,
            GET,
            &format!("/api/imports/collections/{job_id}"),
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let runs = lima_db::queries::collection_sources::list_runs(pool, 10, None)
        .await
        .unwrap();
    assert_eq!(
        (runs.len(), runs[0].reason.as_str(), runs[0].status.as_str()),
        (1, "scheduled", "failed")
    );
}

#[tokio::test]
async fn imported_collections_are_owned_by_the_importer() {
    let w = World::new().await;
    let pool = w.app.state.db.pool();
    let (ana, ben) = (w.app.user_id("ana").await, w.app.user_id("ben").await);
    let make = |owner: String, name: &'static str| async move {
        crate::routes::collection_import::free_collection(
            pool,
            &owner,
            name,
            "from the site",
            "2026-01-01T00:00:00Z",
        )
        .await
        .unwrap()
    };
    let (a1, b1, a2) = (
        make(ana.clone(), "Toys").await,
        make(ben.clone(), "Toys").await,
        make(ana.clone(), "Toys").await,
    );
    assert_eq!(
        (
            a1.name.as_str(),
            a1.owner_id.as_str(),
            a1.visibility.as_str()
        ),
        ("Toys", ana.as_str(), "shared")
    );
    assert_eq!(
        (b1.name.as_str(), b1.owner_id.as_str()),
        ("Toys", ben.as_str()),
        "ben's own Toys is not taken by ana's"
    );
    assert_eq!(
        (a2.name.as_str(), a2.owner_id.as_str()),
        ("Toys (2)", ana.as_str())
    );
}

#[tokio::test]
async fn backups_carry_owners_and_never_users() {
    let w = World::new().await;
    w.app.write("one/a.stl", &stl());
    w.app.write("two/b.stl", &stl());
    w.app.sync("incremental").await;
    let (one, two) = (w.app.project_in("one").await, w.app.project_in("two").await);
    let printed = w.collection(&w.ana, "Printed", "shared").await;
    let secret = w.collection(&w.ben, "Printed", "private").await;
    let admins = w
        .collection(&w.app.admin_cookie(), "Admin only", "private")
        .await;
    w.add(&w.ana, &printed, &one).await;
    w.add(&w.ben, &secret, &one).await;
    w.add(&w.ben, &secret, &two).await;
    w.add(&w.app.admin_cookie(), &admins, &two).await;
    w.call(&w.ana, PUT, &format!("/api/projects/{two}/favourite"), None)
        .await;

    let backup = w.app.get("/api/metadata/export").await;
    let text = backup.to_string();
    assert!(
        !text.contains("password")
            && !text.contains("argon2")
            && !text.contains("session")
            && backup.get("users").is_none(),
        "users never leave the server"
    );
    assert_eq!(backup["version"], 2);
    let col = |owner: &str, name: &str| {
        backup["collections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["owner"] == owner && c["name"] == name)
            .cloned()
            .unwrap_or_else(|| panic!("{owner}/{name}"))
    };
    assert_eq!(col("ana", "Printed")["visibility"], "shared");
    assert_eq!(col("ben", "Printed")["visibility"], "private");
    assert_eq!(col("ana", "Favourites")["system_key"], "favourites");
    assert_eq!(
        backup["collections"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["system_key"] == "favourites")
            .count(),
        5,
        "one per user"
    );
    let owners = |folder: &str| -> Vec<String> {
        let p = backup["projects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["folder_path"] == folder)
            .unwrap();
        let mut o: Vec<String> = p["collections"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["owner"].as_str().unwrap().to_string())
            .collect();
        o.sort();
        o
    };
    assert_eq!(owners("one"), vec!["ana", "ben"]);
    assert_eq!(owners("two"), vec!["admin", "ana", "ben"]);

    // Only admins can export or restore.
    assert_eq!(
        w.call(&w.ana, GET, "/api/metadata/export", None).await.0,
        StatusCode::FORBIDDEN
    );

    // Rebuilt server: ana exists again, ben doesn't. Ada does the restore.
    let app = w.app.rebuilt().await;
    let (ana, ada) = (
        app.user_cookie("ana", "member").await,
        app.user_cookie("ada", "admin").await,
    );
    app.sync("incremental").await;
    let (one, two) = (app.project_in("one").await, app.project_in("two").await);
    let report = app
        .request_as(&ada, POST, "/api/metadata/restore", Some(backup.clone()))
        .await;
    assert_eq!(report.0, StatusCode::OK, "{}", report.1);

    let seen_by = |cookie: String| {
        let app = &app;
        async move {
            let list = app
                .request_as(&cookie, GET, "/api/collections", None)
                .await
                .1;
            let mut v: Vec<(String, String, String)> = list["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|c| c["is_favourites"] == false)
                .map(|c| {
                    (
                        c["owner"].as_str().unwrap().into(),
                        c["name"].as_str().unwrap().into(),
                        c["visibility"].as_str().unwrap().into(),
                    )
                })
                .collect();
            v.sort();
            v
        }
    };
    let t = |o: &str, n: &str, v: &str| (o.to_string(), n.to_string(), v.to_string());
    assert_eq!(
        seen_by(ana.clone()).await,
        vec![t("ana", "Printed", "shared")],
        "ana sees her own; ben's private one went to the restoring admin"
    );
    assert_eq!(
        seen_by(ada.clone()).await,
        vec![
            t("ada", "Printed", "private"),
            t("admin", "Admin only", "private"),
            t("ana", "Printed", "shared")
        ],
        "ben is unknown: his collection goes to the restoring admin; admin exists here and keeps theirs"
    );
    let chips = |cookie: &str, id: &str| {
        let (app, cookie, id) = (&app, cookie.to_string(), id.to_string());
        async move {
            let p = app
                .request_as(&cookie, GET, &format!("/api/projects/{id}"), None)
                .await
                .1;
            (
                p["collections"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| c["name"].as_str().unwrap().to_string())
                    .collect::<Vec<_>>(),
                p["is_favourite"].as_bool().unwrap(),
            )
        }
    };
    assert_eq!(
        chips(&ana, &one).await,
        (vec!["Printed".to_string()], false)
    );
    assert_eq!(
        chips(&ana, &two).await,
        (vec![], true),
        "her favourite came back to her"
    );
    assert_eq!(chips(&ada, &two).await.0, vec!["Admin only", "Printed"]);
    assert!(!chips(&ada, &two).await.1, "ana's favourite is not ada's");
    // Restoring again changes nothing.
    let again = app
        .request_as(&ada, POST, "/api/metadata/restore", Some(backup))
        .await
        .1;
    assert_eq!(
        (
            again["collections_created"].as_i64(),
            again["collection_links_added"].as_i64()
        ),
        (Some(0), Some(0)),
        "{again}"
    );
}

#[tokio::test]
async fn backups_from_before_owners_restore_as_the_restoring_admin() {
    let app = TestApp::new().await;
    app.write("one/a.stl", &stl());
    app.sync("incremental").await;
    let ana = app.user_cookie("ana", "member").await;
    let old = json!({
        "format": "lima-metadata", "version": 1, "exported_at": "2026-01-01T00:00:00Z",
        "collections": [
            { "name": "Desk", "description": "old", "created_at": "2026-01-01T00:00:00Z" },
            { "name": "Favourites", "system_key": "favourites", "created_at": "2026-01-01T00:00:00Z" }
        ],
        "projects": [{
            "folder_path": "one", "name": "One", "created_at": "2026-01-01T00:00:00Z",
            "collections": [
                { "name": "Desk", "added_at": "2026-01-02T00:00:00Z" },
                { "system_key": "favourites", "added_at": "2026-01-02T00:00:00Z" }
            ]
        }]
    });
    let (status, report) = app.request(POST, "/api/metadata/restore", Some(old)).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    let id = app.project_in("one").await;

    let (_, admin_view) = app.request(GET, &format!("/api/projects/{id}"), None).await;
    assert_eq!(
        (
            admin_view["collections"][0]["name"].as_str(),
            admin_view["is_favourite"].as_bool()
        ),
        (Some("Desk"), Some(true))
    );
    let (_, list) = app.request(GET, "/api/collections", None).await;
    let desk = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "Desk")
        .unwrap();
    assert_eq!(
        (desk["owner"].as_str(), desk["visibility"].as_str()),
        (Some("admin"), Some("shared"))
    );
    // Shared, so ana sees it; the favourite stays the admin's.
    let (_, ana_view) = app
        .request_as(&ana, GET, &format!("/api/projects/{id}"), None)
        .await;
    assert_eq!(
        (
            ana_view["collections"][0]["name"].as_str(),
            ana_view["is_favourite"].as_bool()
        ),
        (Some("Desk"), Some(false))
    );
}
