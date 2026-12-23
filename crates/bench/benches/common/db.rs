//! Cases for the library queries of `lima-db`, over a database of 10,000 projects with tags and
//! collections. Each case works on its own copy of the database, made in the setup, and one
//! query run there warms the connection, so a run is just the query.

use std::future::Future;

use lima_db::Db;
use lima_db::queries::duplicates;
use lima_db::queries::metadata::export_metadata;
use lima_db::queries::projects::{ProjectFilter, ProjectSort, list_projects};
use lima_db::queries::projects_search::search_projects;
use lima_db::queries::projects_summary::library_stats;
use sqlx::{Pool, Sqlite};

use super::fixtures as fx;
use super::{Case, Env, Fixture, Run, case, runtime};

static PROJECTS: Fixture = Fixture {
    name: "projects-10k.db",
    build: fx::projects_db_10k,
};

/// The same projects with every file hashed, as after a scan, and 1,000 projects that duplicate others.
static HASHED: Fixture = Fixture {
    name: "projects-hashed-10k.db",
    build: fx::projects_db_10k_hashed,
};

pub fn cases() -> Vec<Case> {
    vec![
        case("db/query/list-page", &PROJECTS, list_page),
        case("db/query/list-tag-and-collection", &PROJECTS, list_filtered),
        case("db/query/search-text", &PROJECTS, search_text),
        // Every sort the library offers, as the UI asks for it the first time.
        case("db/query/list-sort-created", &PROJECTS, |e| {
            list_sorted(e, ProjectSort::Created, true)
        }),
        case("db/query/list-sort-name", &PROJECTS, |e| {
            list_sorted(e, ProjectSort::Name, false)
        }),
        case("db/query/list-sort-modified", &PROJECTS, |e| {
            list_sorted(e, ProjectSort::Modified, true)
        }),
        case("db/query/list-sort-size", &PROJECTS, |e| {
            list_sorted(e, ProjectSort::Size, true)
        }),
        case("db/query/list-sort-files", &PROJECTS, |e| {
            list_sorted(e, ProjectSort::Files, true)
        }),
        // A sort with a tag filter on top.
        case(
            "db/query/list-sort-size-tagged",
            &PROJECTS,
            list_size_tagged,
        ),
        case("db/query/library-stats", &PROJECTS, stats),
        case("db/query/duplicates-report", &HASHED, duplicate_report),
        case("db/query/find-similar", &HASHED, find_similar),
        case("db/query/export-metadata", &HASHED, export),
    ]
}

/// The size of a page of the library.
const PAGE: i64 = 60;

fn list_page(env: &Env) -> Run {
    timed(
        env,
        |pool| async move {
            let filter = ProjectFilter::default();
            list_projects(&pool, PAGE, None, ProjectSort::Updated, true, &filter).await
        },
        |rows| !rows.is_empty(),
    )
}

fn list_sorted(env: &Env, sort: ProjectSort, descending: bool) -> Run {
    timed(
        env,
        move |pool| async move {
            let filter = ProjectFilter::default();
            list_projects(&pool, PAGE, None, sort, descending, &filter).await
        },
        |rows| !rows.is_empty(),
    )
}

/// A sort with a filter on top: the tag `PLA` is on a third of the projects.
fn list_size_tagged(env: &Env) -> Run {
    timed(
        env,
        |pool| async move {
            let filter = ProjectFilter {
                tag_names: vec!["pla".into()],
                ..Default::default()
            };
            list_projects(&pool, PAGE, None, ProjectSort::Size, true, &filter).await
        },
        |rows| !rows.is_empty(),
    )
}

/// The totals line of the library page.
fn stats(env: &Env) -> Run {
    timed(
        env,
        |pool| async move { library_stats(&pool).await },
        |s| s.projects == fx::DB_PROJECTS as i64,
    )
}

/// The report of the duplicates page: 1,000 pairs of projects with the same models.
fn duplicate_report(env: &Env) -> Run {
    timed(
        env,
        |pool| async move { duplicates::find(&pool).await },
        |r| r.project_groups.len() == 1_000,
    )
}

/// What an import asks before it creates a project: does the library already have these models?
fn find_similar(env: &Env) -> Run {
    // The models of project 0, which project 9,000 has too.
    let hashes: Vec<String> = (1..=2).map(|f| format!("{:064x}", f * 1_000_000)).collect();
    timed(
        env,
        move |pool| {
            let hashes = hashes.clone();
            async move { duplicates::find_similar(&pool, &hashes).await }
        },
        Option::is_some,
    )
}

/// The whole library's metadata, as a backup and the export download read it.
fn export(env: &Env) -> Run {
    timed(
        env,
        |pool| async move { export_metadata(&pool, "2026-01-01T00:00:00Z").await },
        |b| b.projects.len() == fx::DB_PROJECTS,
    )
}

fn list_filtered(env: &Env) -> Run {
    timed(
        env,
        |pool| async move {
            // By name, as the search syntax gives them: `#pla in:desk`.
            let filter = ProjectFilter {
                tag_names: vec!["pla".into()],
                collections: vec!["desk".into()],
                ..Default::default()
            };
            list_projects(&pool, PAGE, None, ProjectSort::Updated, true, &filter).await
        },
        |rows| !rows.is_empty(),
    )
}

fn search_text(env: &Env) -> Run {
    timed(
        env,
        |pool| async move {
            search_projects(&pool, "dragon", PAGE, None, &ProjectFilter::default()).await
        },
        |rows| !rows.is_empty(),
    )
}

/// Opens a copy of the database in the setup and returns the run of `query` on it. `found` says
/// whether the answer is the one a working fixture gives, so a broken fixture cannot pass for a
/// fast query. One run in the setup warms the connection.
fn timed<T: 'static, F: Future<Output = Result<T, sqlx::Error>> + 'static>(
    env: &Env,
    query: impl Fn(Pool<Sqlite>) -> F + 'static,
    found: fn(&T) -> bool,
) -> Run {
    let copy = env.scratch.join("projects.db");
    std::fs::copy(&env.path, &copy).unwrap();
    let rt = runtime();
    let db = rt
        .block_on(Db::connect(&format!("sqlite:{}?mode=rw", copy.display())))
        .unwrap();
    let warm = rt.block_on(query(db.pool().clone())).unwrap();
    assert!(
        found(&warm),
        "the query did not find what the fixture holds"
    );
    Box::new(move || Box::new(rt.block_on(query(db.pool().clone())).unwrap()))
}
