//! Cases for scanning a library folder into the database (`lima_indexer::sync`).
//!
//! A scan covers reading the folders, hashing, the database writes, and the thumbnails of the
//! models and pictures, which the scan waits for. The first scan of each run starts from a fresh
//! copy of an empty, migrated database, so it also includes that copy (a few hundred KB) and
//! opening it.

use std::path::{Path, PathBuf};

use lima_db::Db;
use lima_indexer::sync::{SyncManager, SyncMode, SyncReason};

use super::fixtures as fx;
use super::{Case, Env, Fixture, Output, Run, case, runtime};

static LIBRARY: Fixture = Fixture {
    name: "library-1000-projects",
    build: fx::library_1000_projects,
};

static MESHES: Fixture = Fixture {
    name: "library-16-dense-3mf",
    build: fx::library_mesh_heavy,
};

pub fn cases() -> Vec<Case> {
    vec![
        case("indexer/scan/library-1000x5", &LIBRARY, scan_new),
        case("indexer/scan/rescan-unchanged-1000x5", &LIBRARY, rescan),
        // Many big models at once: the scan renders a preview of each, several at a time.
        case("indexer/scan/library-16-dense-3mf", &MESHES, scan_meshes),
    ]
}

/// An empty database with every migration applied.
fn empty_db(env: &Env) -> PathBuf {
    let path = env.scratch.join("empty.db");
    runtime().block_on(async {
        let db = Db::connect(&format!("sqlite:{}?mode=rwc", path.display()))
            .await
            .unwrap();
        db.migrate().await.unwrap();
        db.pool().close().await;
    });
    path
}

/// A fresh copy of `template` in `dir`, opened, with a manager that scans `library`.
async fn open(template: &Path, dir: &Path, library: &Path) -> (Db, SyncManager) {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join("lima.db");
    std::fs::copy(template, &path).unwrap();
    let db = Db::connect(&format!("sqlite:{}?mode=rw", path.display()))
        .await
        .unwrap();
    let manager = SyncManager::new(db.pool().clone(), library, dir.join("thumbs"))
        .await
        .unwrap();
    (db, manager)
}

/// One run over the whole library, waited for. A fixture must scan cleanly, with `added` new projects.
async fn sync(
    db: &Db,
    manager: &SyncManager,
    mode: SyncMode,
    projects: usize,
    added: usize,
    strict: bool,
) {
    let run = manager.start(mode, SyncReason::Manual).await.unwrap();
    manager.wait_idle().await;
    if strict {
        let done = lima_db::queries::sync::get_run(db.pool(), &run.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(done.status, "complete", "{}", done.error);
        assert_eq!(done.stats.projects_total, projects as u64);
        assert_eq!(done.stats.projects_added, added as u64);
    }
}

/// Removes the folder a run wrote (its database and thumbnails) when dropped.
struct RunDir(PathBuf);

impl Drop for RunDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The first scan of the library, into an empty database.
fn scan_new(env: &Env) -> Run {
    scan_new_of(env, fx::LIBRARY_PROJECTS)
}

/// The first scan of a library of dense 3MF models.
fn scan_meshes(env: &Env) -> Run {
    scan_new_of(env, fx::MESH_LIBRARY_PROJECTS)
}

fn scan_new_of(env: &Env, projects: usize) -> Run {
    let (library, scratch, strict) = (env.path.clone(), env.scratch.clone(), env.strict);
    let (rt, template) = (runtime(), empty_db(env));
    let mut n = 0;
    Box::new(move || -> Output {
        n += 1;
        let dir = scratch.join(format!("run-{n}"));
        let (db, manager) = rt.block_on(async {
            let (db, manager) = open(&template, &dir, &library).await;
            sync(&db, &manager, SyncMode::Full, projects, projects, strict).await;
            (db, manager)
        });
        Box::new((db, manager, RunDir(dir)))
    })
}

/// Another scan of the library, already scanned, with nothing changed (what the server does when
/// it starts and on a manual incremental sync).
fn rescan(env: &Env) -> Run {
    let (library, strict) = (env.path.clone(), env.strict);
    let (rt, template) = (runtime(), empty_db(env));
    let (db, manager) = rt.block_on(async {
        let (db, manager) = open(&template, &env.scratch.join("scanned"), &library).await;
        sync(
            &db,
            &manager,
            SyncMode::Full,
            fx::LIBRARY_PROJECTS,
            fx::LIBRARY_PROJECTS,
            strict,
        )
        .await;
        (db, manager)
    });
    Box::new(move || -> Output {
        rt.block_on(sync(
            &db,
            &manager,
            SyncMode::Incremental,
            fx::LIBRARY_PROJECTS,
            0,
            strict,
        ));
        Box::new(())
    })
}
