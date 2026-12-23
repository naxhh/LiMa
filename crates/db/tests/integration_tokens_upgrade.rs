//! The migration that makes integration tokens per user: the one global Bambu token goes to the
//! first admin.

use std::borrow::Cow;

use lima_db::Db;
use sqlx::{Pool, Sqlite};

const TOKENS_MIGRATION: i64 = 20261226120000;
const T: &str = "2026-01-01T00:00:00Z";

async fn run(pool: &Pool<Sqlite>, sql: &str) {
    sqlx::query(sql)
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// A database on the schema the previous release left, with a global Bambu token.
async fn before_the_migration() -> Db {
    let dir = std::env::temp_dir().join(format!("lima-upgrade-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = Db::connect(&format!("sqlite:{}?mode=rwc", dir.join("t.db").display()))
        .await
        .unwrap();
    let mut before = sqlx::migrate!("../../migrations");
    before.migrations = Cow::Owned(
        before
            .migrations
            .iter()
            .filter(|m| m.version < TOKENS_MIGRATION)
            .cloned()
            .collect(),
    );
    before.run(db.pool()).await.unwrap();
    let columns: Vec<String> =
        sqlx::query_scalar("SELECT name FROM pragma_table_info('integration_tokens')")
            .fetch_all(db.pool())
            .await
            .unwrap();
    assert!(
        !columns.contains(&"user_id".to_string()),
        "still the old schema"
    );
    run(
        db.pool(),
        &format!("INSERT INTO integration_tokens (name, token, updated_at) VALUES ('bambu', 'secret', '{T}')"),
    )
    .await;
    db
}

async fn tokens(pool: &Pool<Sqlite>) -> Vec<(String, String, String)> {
    sqlx::query_as(
        "SELECT u.username, t.name, t.token FROM integration_tokens t JOIN users u ON u.id = t.user_id ORDER BY u.username",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn the_global_token_goes_to_the_first_admin() {
    let db = before_the_migration().await;
    let pool = db.pool();
    // Created before the seeded admin (which is made when the database is), so the first admin.
    run(pool, &format!("INSERT INTO users (id, username, role, created_at, updated_at) VALUES ('u-early', 'early', 'admin', '2020-01-01T00:00:00Z', '{T}')")).await;
    run(pool, &format!("INSERT INTO users (id, username, role, created_at, updated_at) VALUES ('u-member', 'member', 'member', '2019-01-01T00:00:00Z', '{T}')")).await;

    db.migrate().await.unwrap();

    assert_eq!(
        tokens(pool).await,
        vec![("early".into(), "bambu".into(), "secret".into())]
    );
}

#[tokio::test]
async fn the_seeded_admin_gets_it_when_nobody_else_is_an_admin() {
    let db = before_the_migration().await;
    let pool = db.pool();

    db.migrate().await.unwrap();

    assert_eq!(
        tokens(pool).await,
        vec![("admin".into(), "bambu".into(), "secret".into())]
    );
}

#[tokio::test]
async fn the_token_is_dropped_when_there_is_no_admin() {
    let db = before_the_migration().await;
    let pool = db.pool();
    run(pool, "UPDATE users SET role = 'member'").await;

    db.migrate().await.unwrap();

    assert!(tokens(pool).await.is_empty());
}

#[tokio::test]
async fn each_user_keeps_their_own_token() {
    let db = before_the_migration().await;
    db.migrate().await.unwrap();
    let pool = db.pool();
    run(pool, &format!("INSERT INTO users (id, username, role, created_at, updated_at) VALUES ('u-ana', 'ana', 'member', '{T}', '{T}')")).await;

    lima_db::queries::collection_sources::set_token(pool, "u-ana", "bambu", "anas", T)
        .await
        .unwrap();

    let all = tokens(pool).await;
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all.contains(&("ana".into(), "bambu".into(), "anas".into())));
    assert!(all.contains(&("admin".into(), "bambu".into(), "secret".into())));
}
