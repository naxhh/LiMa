//! The attribution migration only adds two nullable columns: every existing row keeps its
//! data and gets NULL.

use std::borrow::Cow;

use lima_db::Db;
use sqlx::{Pool, Sqlite};

const ATTRIBUTION_MIGRATION: i64 = 20261224120000;
const T: &str = "2026-01-01T00:00:00Z";

async fn run(pool: &Pool<Sqlite>, sql: &str) {
    sqlx::query(sql)
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

async fn dump(pool: &Pool<Sqlite>, table: &str, columns: &str, order: &str) -> Vec<String> {
    sqlx::query_scalar(&format!(
        "SELECT json_array({columns}) FROM {table} ORDER BY {order}"
    ))
    .fetch_all(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_populated_database_keeps_everything_and_gets_no_attribution() {
    let dir = std::env::temp_dir().join(format!("lima-upgrade-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = Db::connect(&format!("sqlite:{}?mode=rwc", dir.join("t.db").display()))
        .await
        .unwrap();
    let pool = db.pool();

    let mut before = sqlx::migrate!("../../migrations");
    before.migrations = Cow::Owned(
        before
            .migrations
            .iter()
            .filter(|m| m.version < ATTRIBUTION_MIGRATION)
            .cloned()
            .collect(),
    );
    before.run(pool).await.unwrap();
    let columns: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info('projects')")
        .fetch_all(pool)
        .await
        .unwrap();
    assert!(
        !columns.contains(&"created_by".to_string()),
        "still the old schema"
    );

    for (id, folder) in [("p1", "dragon"), ("p2", "benchy")] {
        run(pool, &format!("INSERT INTO projects (id, folder_path, name, description, created_at, updated_at) VALUES ('{id}', '{folder}', '{folder}', 'about {folder}', '{T}', '{T}')")).await;
    }
    run(pool, &format!("INSERT INTO trash (id, folder_path, name, file_count, size_bytes, snapshot, trashed_at) VALUES ('t1', 'old', 'old', 2, 10, '{{}}', '{T}')")).await;
    run(pool, &format!("INSERT INTO trash (id, folder_path, name, file_count, size_bytes, snapshot, trashed_at, file_path) VALUES ('t2', 'old', 'old', 1, 5, '{{}}', '{T}', 'a.stl')")).await;
    let projects = "id, folder_path, name, description, main_image_id, created_at, updated_at, last_scanned_at, source_url";
    let trash = "id, folder_path, name, file_count, size_bytes, snapshot, trashed_at, file_path";
    let (projects_before, trash_before) = (
        dump(pool, "projects", projects, "id").await,
        dump(pool, "trash", trash, "id").await,
    );

    db.migrate().await.unwrap();

    assert_eq!(
        dump(pool, "projects", projects, "id").await,
        projects_before,
        "projects unchanged"
    );
    assert_eq!(
        dump(pool, "trash", trash, "id").await,
        trash_before,
        "trash unchanged"
    );
    let with_creator: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM projects WHERE created_by IS NOT NULL")
            .fetch_one(pool)
            .await
            .unwrap();
    let with_deleter: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM trash WHERE deleted_by IS NOT NULL")
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!((with_creator, with_deleter), (0, 0));
    let violations: Vec<(String,)> =
        sqlx::query_as("SELECT \"table\" FROM pragma_foreign_key_check")
            .fetch_all(pool)
            .await
            .unwrap();
    assert!(violations.is_empty(), "{violations:?}");

    // The links point at users and are dropped (not the rows) if a user goes.
    run(pool, &format!("INSERT INTO users (id, username, role, created_at, updated_at) VALUES ('u2', 'ana', 'member', '{T}', '{T}')")).await;
    run(
        pool,
        "UPDATE projects SET created_by = 'u2' WHERE id = 'p1'",
    )
    .await;
    run(pool, "UPDATE trash SET deleted_by = 'u2' WHERE id = 't1'").await;
    let res = sqlx::query("UPDATE projects SET created_by = 'nobody' WHERE id = 'p2'")
        .execute(pool)
        .await;
    assert!(res.is_err(), "created_by must be a user");
    run(pool, "DELETE FROM users WHERE id = 'u2'").await;
    let (projects_left, creator): (i64, Option<String>) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM projects), (SELECT created_by FROM projects WHERE id = 'p1')",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!((projects_left, creator), (2, None));
    let _ = std::fs::remove_dir_all(dir);
}
