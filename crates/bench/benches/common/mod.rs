//! Shared by the `speed` and `memory` targets: one registry of cases, so both report the same ids.
//!
//! To add a benchmark, register a fixture (a file generated on first use) and a case in the
//! `cases()` of a module under `common/` (see `indexer.rs`), then list that module in `all()`.
//! Both targets pick it up; nothing else changes.

#![allow(dead_code)] // each target uses a different part of this

mod db;
mod fixtures;
mod indexer;
mod scan;

use std::any::Any;
use std::fmt::Debug;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A file or folder the cases read, generated deterministically (fixed seed) into the fixtures
/// folder the first time it is needed and reused afterwards.
pub struct Fixture {
    /// Name inside the fixtures folder.
    pub name: &'static str,
    /// Writes the file, or creates the folder and fills it, at the given path.
    pub build: fn(&Path),
}

/// What a case's setup gets.
pub struct Env {
    /// The fixture (or corpus file) the case reads: a file, or a folder for a library fixture.
    pub path: PathBuf,
    /// An empty folder for whatever the case writes, removed afterwards.
    pub scratch: PathBuf,
    /// Fixtures must work, so errors panic. Files from `LIMA_BENCH_CORPUS` may be anything, so
    /// their errors are ignored.
    pub strict: bool,
}

/// What one run returns. It is dropped outside the timed region (and after the memory peak is
/// read), so cleaning up costs nothing.
pub type Output = Box<dyn Any>;

/// One run of the thing being measured. Everything not worth measuring (loading an input mesh,
/// say) happens in the setup that creates this.
pub type Run = Box<dyn FnMut() -> Output>;

pub enum Input {
    Fixture(&'static Fixture),
    File(PathBuf),
}

pub struct Case {
    /// `<crate>/<area>/<case>`, the same for speed and memory.
    pub id: String,
    pub input: Input,
    pub setup: fn(&Env) -> Run,
}

pub fn case(id: &str, fixture: &'static Fixture, setup: fn(&Env) -> Run) -> Case {
    Case {
        id: id.to_string(),
        input: Input::Fixture(fixture),
        setup,
    }
}

/// Every case. A new group of cases is one more line here.
pub fn all() -> Vec<Case> {
    let mut cases = Vec::new();
    cases.extend(indexer::cases());
    cases.extend(scan::cases());
    cases.extend(db::cases());
    cases
}

/// A current-thread runtime, built in a case's setup so it is not part of what is measured.
pub fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

/// Runs `r`; a fixture that fails is a broken benchmark, a corpus file that fails is just skipped.
pub fn check<T, E: Debug>(strict: bool, r: Result<T, E>) -> Option<T> {
    match r {
        Ok(v) => Some(v),
        Err(e) if strict => panic!("benchmark failed: {e:?}"),
        Err(_) => None,
    }
}

impl Case {
    /// Makes sure the input file exists (generating a fixture if needed) and returns its path.
    pub fn prepare(&self) -> PathBuf {
        match &self.input {
            Input::File(path) => path.clone(),
            Input::Fixture(fixture) => fixtures::materialize(fixture),
        }
    }

    /// Runs the setup. Keep the result alive while measuring: dropping it removes the scratch folder.
    pub fn start(&self) -> Started {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let scratch = std::env::temp_dir().join(format!("lima-bench-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&scratch).unwrap();
        let env = Env {
            path: self.prepare(),
            scratch: scratch.clone(),
            strict: matches!(self.input, Input::Fixture(_)),
        };
        Started {
            run: (self.setup)(&env),
            scratch,
        }
    }
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

pub struct Started {
    pub run: Run,
    scratch: PathBuf,
}

impl Drop for Started {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.scratch);
    }
}
