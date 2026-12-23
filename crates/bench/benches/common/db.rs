//! Cases for the library queries of `lima-db`, over a database of 10,000 projects with tags and
//! collections. Each case works on its own copy of the database, made in the setup, and one
//! query run there warms the connection, so a run is just the query.

use std::future::Future;

use lima_db::Db;
use lima_db::queries::projects::{ProjectFilter, ProjectSort, list_projects};
use lima_db::queries::projects_search::search_projects;
use sqlx::{Pool, Sqlite};

use super::fixtures as fx;
use super::{Case, Env, Fixture, Run, case, runtime};

static PROJECTS: Fixture = Fixture {
    name: "projects-10k.db",
    build: fx::projects_db_10k,
};

pub fn cases() -> Vec<Case> {
    vec![
        case("db/query/list-page", &PROJECTS, list_page),
        case("db/query/list-tag-and-collection", &PROJECTS, list_filtered),
        case("db/query/search-text", &PROJECTS, search_text),
    ]
}

/// The size of a page of the library.
const PAGE: i64 = 60;

fn list_page(env: &Env) -> Run {
    timed(env, |pool| async move {
        let filter = ProjectFilter::default();
        list_projects(&pool, PAGE, None, ProjectSort::Updated, true, &filter).await
    })
}

fn list_filtered(env: &Env) -> Run {
    timed(env, |pool| async move {
        // By name, as the search syntax gives them: `#pla in:desk`.
        let filter = ProjectFilter {
            tag_names: vec!["pla".into()],
            collections: vec!["desk".into()],
            ..Default::default()
        };
        list_projects(&pool, PAGE, None, ProjectSort::Updated, true, &filter).await
    })
}

fn search_text(env: &Env) -> Run {
    timed(env, |pool| async move {
        search_projects(&pool, "dragon", PAGE, None, &ProjectFilter::default()).await
    })
}

/// Opens a copy of the database in the setup and returns the run of `query` on it. The query must
/// find something, so a broken fixture cannot pass for a fast query.
fn timed<T: 'static, F: Future<Output = Result<Vec<T>, sqlx::Error>> + 'static>(
    env: &Env,
    query: impl Fn(Pool<Sqlite>) -> F + 'static,
) -> Run {
    let copy = env.scratch.join("projects.db");
    std::fs::copy(&env.path, &copy).unwrap();
    let rt = runtime();
    let db = rt
        .block_on(Db::connect(&format!("sqlite:{}?mode=rw", copy.display())))
        .unwrap();
    let warm = rt.block_on(query(db.pool().clone())).unwrap();
    assert!(!warm.is_empty(), "the query found nothing");
    Box::new(move || Box::new(rt.block_on(query(db.pool().clone())).unwrap()))
}
