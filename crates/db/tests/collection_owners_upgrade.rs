//! The migration that gives collections an owner rebuilds the table. It has to keep every row
//! that points at a collection, which the table swap would otherwise cascade-delete.

use std::borrow::Cow;

use lima_db::Db;
use sqlx::{Pool, Sqlite};

const OWNERS_MIGRATION: i64 = 20261223120000;
const T: &str = "2026-01-01T00:00:00Z";

async fn run(pool: &Pool<Sqlite>, sql: &str) {
    sqlx::query(sql)
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// Every row of a table as a JSON array per row, in a fixed order.
async fn dump(pool: &Pool<Sqlite>, table: &str, columns: &str, order: &str) -> Vec<String> {
    sqlx::query_scalar(&format!(
        "SELECT json_array({columns}) FROM {table} ORDER BY {order}"
    ))
    .fetch_all(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_populated_database_keeps_everything_and_gives_it_to_admin() {
    let dir = std::env::temp_dir().join(format!("lima-upgrade-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = Db::connect(&format!("sqlite:{}?mode=rwc", dir.join("t.db").display()))
        .await
        .unwrap();
    let pool = db.pool();

    // The schema as the previous release left it.
    let mut before = sqlx::migrate!("../../migrations");
    before.migrations = Cow::Owned(
        before
            .migrations
            .iter()
            .filter(|m| m.version < OWNERS_MIGRATION)
            .cloned()
            .collect(),
    );
    before.run(pool).await.unwrap();
    let columns: Vec<String> =
        sqlx::query_scalar("SELECT name FROM pragma_table_info('collections')")
            .fetch_all(pool)
            .await
            .unwrap();
    assert!(
        !columns.contains(&"owner_id".to_string()),
        "still the old schema"
    );

    for (id, folder) in [("p1", "dragon"), ("p2", "bins"), ("p3", "benchy")] {
        run(pool, &format!("INSERT INTO projects (id, folder_path, name, created_at, updated_at) VALUES ('{id}', '{folder}', '{folder}', '{T}', '{T}')")).await;
    }
    run(pool, &format!("INSERT INTO collections (id, name, description, system_key, created_at, updated_at) VALUES ('c-fav', 'Favourites', '', 'favourites', '{T}', '{T}')")).await;
    run(pool, &format!("INSERT INTO collections (id, name, description, created_at, updated_at) VALUES ('c-printed', 'Printed', 'things I printed', '{T}', '2026-02-01T00:00:00Z')")).await;
    run(pool, &format!("INSERT INTO collections (id, name, description, created_at, updated_at) VALUES ('c-toys', 'Toys', '', '{T}', '{T}')")).await;
    run(pool, &format!("INSERT INTO collections (id, name, created_at, updated_at) VALUES ('c-empty', 'Empty', '{T}', '{T}')")).await;
    for (c, p, at) in [
        ("c-fav", "p1", "2026-01-02T00:00:00Z"),
        ("c-printed", "p1", "2026-01-03T00:00:00Z"),
        ("c-printed", "p2", "2026-01-04T00:00:00Z"),
        ("c-toys", "p3", "2026-01-05T00:00:00Z"),
    ] {
        run(pool, &format!("INSERT INTO collection_projects (collection_id, project_id, created_at) VALUES ('{c}', '{p}', '{at}')")).await;
    }
    run(pool, &format!("INSERT INTO collection_sources (id, collection_id, source, source_id, url, keep_in_sync, last_synced_at, created_at) VALUES ('s1', 'c-toys', 'makerworld', '118240', 'https://makerworld.com/en/collections/118240', 1, '{T}', '{T}')")).await;
    run(pool, "INSERT INTO collection_source_items (source_ref, model_id, model_url, name, project_id, imported, excluded) VALUES ('s1', 'm1', 'https://makerworld.com/en/models/1', 'Benchy', 'p3', 1, 0)").await;
    run(pool, "INSERT INTO collection_source_items (source_ref, model_id, model_url, name, project_id, imported, excluded) VALUES ('s1', 'm2', 'https://makerworld.com/en/models/2', 'Left out', NULL, 0, 1)").await;
    run(pool, &format!("INSERT INTO collection_sync_runs (id, collection_id, collection_name, source, reason, status, started_at) VALUES ('r1', 'c-toys', 'Toys', 'makerworld', 'import', 'complete', '{T}')")).await;

    let projects = dump(
        pool,
        "collection_projects",
        "collection_id, project_id, created_at",
        "collection_id, project_id",
    )
    .await;
    let sources = dump(pool, "collection_sources", "id, collection_id, source, source_id, url, keep_in_sync, last_synced_at, last_error, created_at", "id").await;
    let items = dump(
        pool,
        "collection_source_items",
        "source_ref, model_id, model_url, name, project_id, imported, excluded, last_error",
        "source_ref, model_id",
    )
    .await;
    let runs = dump(
        pool,
        "collection_sync_runs",
        "id, collection_id, collection_name, source, reason, status, started_at",
        "id",
    )
    .await;
    let old_collections = dump(
        pool,
        "collections",
        "id, name, description, system_key, created_at, updated_at",
        "id",
    )
    .await;
    assert_eq!(
        (
            projects.len(),
            sources.len(),
            items.len(),
            runs.len(),
            old_collections.len()
        ),
        (4, 1, 2, 1, 4)
    );

    db.migrate().await.unwrap();

    assert_eq!(
        dump(
            pool,
            "collection_projects",
            "collection_id, project_id, created_at",
            "collection_id, project_id"
        )
        .await,
        projects,
        "memberships kept, with their dates"
    );
    assert_eq!(dump(pool, "collection_sources", "id, collection_id, source, source_id, url, keep_in_sync, last_synced_at, last_error, created_at", "id").await, sources, "sources kept");
    assert_eq!(
        dump(
            pool,
            "collection_source_items",
            "source_ref, model_id, model_url, name, project_id, imported, excluded, last_error",
            "source_ref, model_id"
        )
        .await,
        items,
        "source items kept"
    );
    assert_eq!(
        dump(
            pool,
            "collection_sync_runs",
            "id, collection_id, collection_name, source, reason, status, started_at",
            "id"
        )
        .await,
        runs,
        "sync history kept"
    );
    let projects_left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM projects")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(projects_left, 3);

    let admin: String = sqlx::query_scalar("SELECT id FROM users WHERE username = 'admin'")
        .fetch_one(pool)
        .await
        .unwrap();
    let rows = dump(
        pool,
        "collections",
        "id, name, description, system_key, owner_id, visibility, updated_at",
        "id",
    )
    .await;
    let expected = |id: &str,
                    name: &str,
                    description: &str,
                    key: Option<&str>,
                    visibility: &str,
                    updated: &str| {
        serde_json::json!([id, name, description, key, admin, visibility, updated]).to_string()
    };
    assert_eq!(
        rows,
        vec![
            expected("c-empty", "Empty", "", None, "shared", T),
            expected("c-fav", "Favourites", "", Some("favourites"), "private", T),
            expected(
                "c-printed",
                "Printed",
                "things I printed",
                None,
                "shared",
                "2026-02-01T00:00:00Z"
            ),
            expected("c-toys", "Toys", "", None, "shared", T),
        ],
        "same ids, all admin's; Favourites private"
    );

    let violations: Vec<(String,)> =
        sqlx::query_as("SELECT \"table\" FROM pragma_foreign_key_check")
            .fetch_all(pool)
            .await
            .unwrap();
    assert!(violations.is_empty(), "{violations:?}");
    let enforced: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(enforced, 1);

    // Names are now unique per owner.
    run(pool, &format!("INSERT INTO users (id, username, role, created_at, updated_at) VALUES ('u2', 'ana', 'member', '{T}', '{T}')")).await;
    run(pool, &format!("INSERT INTO collections (id, name, owner_id, created_at, updated_at) VALUES ('ana-printed', 'Printed', 'u2', '{T}', '{T}')")).await;
    run(pool, &format!("INSERT INTO collections (id, name, system_key, owner_id, visibility, created_at, updated_at) VALUES ('ana-fav', 'Favourites', 'favourites', 'u2', 'private', '{T}', '{T}')")).await;
    for (id, name, key) in [
        ("dup-name", "Printed", None),
        ("dup-fav", "Other", Some("favourites")),
    ] {
        let owner = if key.is_some() { "u2" } else { admin.as_str() };
        let res = sqlx::query("INSERT INTO collections (id, name, system_key, owner_id, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)")
            .bind(id).bind(name).bind(key).bind(owner).bind(T).execute(pool).await;
        assert!(res.is_err(), "{id} should be refused");
    }
    let res = sqlx::query("INSERT INTO collections (id, name, owner_id, visibility, created_at, updated_at) VALUES ('bad', 'x', ?1, 'secret', ?2, ?2)").bind(&admin).bind(T).execute(pool).await;
    assert!(res.is_err(), "visibility is shared or private");

    // The child tables still point at the new table: deleting a collection cascades.
    run(pool, "DELETE FROM collections WHERE id = 'c-toys'").await;
    for table in ["collection_sources", "collection_source_items"] {
        let left: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table}"))
            .fetch_one(pool)
            .await
            .unwrap();
        assert_eq!(left, 0, "{table}");
    }
    let left: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM collection_projects WHERE collection_id = 'c-toys'",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(left, 0);

    // Startup gives the users that have none a Favourites collection.
    lima_db::queries::collections::ensure_all_favourites(pool, T)
        .await
        .unwrap();
    let favs: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM collections WHERE system_key = 'favourites'")
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(favs, 2);
    let _ = std::fs::remove_dir_all(dir);
}
