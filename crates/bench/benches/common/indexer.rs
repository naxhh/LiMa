//! Cases for the `lima-indexer` crate: thumbnails, model previews, hashing, archives.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use lima_domain::disk::DiskGuard;
use lima_indexer::{archive, hash, model_thumbs, preview_mesh, thumbnails};

use super::fixtures as fx;
use super::{Case, Env, Fixture, Input, Output, Run, case, check};

static JPEG_24MP: Fixture = Fixture {
    name: "jpeg-24mp-progressive.jpg",
    build: fx::jpeg_24mp_progressive,
};
static JPEG_21MP: Fixture = Fixture {
    name: "jpeg-21mp-baseline.jpg",
    build: fx::jpeg_21mp_baseline,
};
static PNG_12MP: Fixture = Fixture {
    name: "png-12mp.png",
    build: fx::png_12mp,
};
static STL_1M: Fixture = Fixture {
    name: "stl-1m-tris.stl",
    build: fx::stl_1m,
};
static OBJ_1M: Fixture = Fixture {
    name: "obj-1m-tris.obj",
    build: fx::obj_1m,
};
static MF_1M: Fixture = Fixture {
    name: "3mf-1m-tris.3mf",
    build: fx::threemf_1m,
};
static MF_4M: Fixture = Fixture {
    name: "3mf-4m-tris.3mf",
    build: fx::threemf_4m,
};
static BLOB: Fixture = Fixture {
    name: "blob-128mib.bin",
    build: fx::blob_128mib,
};
static ZIP_2000: Fixture = Fixture {
    name: "zip-2000-entries.zip",
    build: fx::zip_2000_entries,
};

pub fn cases() -> Vec<Case> {
    let mut cases = vec![
        case(
            "indexer/thumbnail/jpeg-24mp-progressive",
            &JPEG_24MP,
            thumbnail,
        ),
        case(
            "indexer/thumbnail/jpeg-21mp-baseline",
            &JPEG_21MP,
            thumbnail,
        ),
        case("indexer/thumbnail/png-12mp", &PNG_12MP, thumbnail),
        case("indexer/mesh/stl-1m-tris", &STL_1M, mesh),
        case("indexer/mesh/3mf-1m-tris", &MF_1M, mesh),
        case("indexer/mesh/3mf-4m-tris", &MF_4M, mesh),
        case("indexer/mesh/obj-1m-tris", &OBJ_1M, mesh),
        case("indexer/preview/stl-1m-tris", &STL_1M, preview),
        case("indexer/preview/3mf-1m-tris", &MF_1M, preview),
        case("indexer/preview/3mf-4m-tris", &MF_4M, preview),
        case("indexer/preview/obj-1m-tris", &OBJ_1M, preview),
        case(
            "indexer/preview-mesh/build-1m-tris",
            &STL_1M,
            preview_mesh_build,
        ),
        case(
            "indexer/preview-mesh/encode-200k-tris",
            &STL_1M,
            preview_mesh_encode,
        ),
        case("indexer/hash/file-128mib", &BLOB, hash_file),
        case("indexer/archive/list-2000-entries", &ZIP_2000, archive_list),
        case(
            "indexer/archive/extract-2000-entries",
            &ZIP_2000,
            archive_extract,
        ),
    ];
    cases.extend(corpus());
    cases
}

fn thumbnail(env: &Env) -> Run {
    let (source, dest, strict) = (env.path.clone(), env.scratch.join("thumb.jpg"), env.strict);
    Box::new(move || Box::new(check(strict, thumbnails::generate(&source, &dest))))
}

fn mesh(env: &Env) -> Run {
    let (source, strict) = (env.path.clone(), env.strict);
    Box::new(move || Box::new(check(strict, model_thumbs::mesh(&source))))
}

fn preview(env: &Env) -> Run {
    let (source, strict) = (env.path.clone(), env.strict);
    Box::new(move || Box::new(check(strict, model_thumbs::preview(&source))))
}

/// The triangles of a model, read once in the setup.
fn load_mesh(env: &Env) -> Vec<model_thumbs::Tri> {
    model_thumbs::mesh(&env.path).unwrap()
}

fn preview_mesh_build(env: &Env) -> Run {
    let tris = load_mesh(env);
    Box::new(move || {
        Box::new(preview_mesh::build(
            &tris,
            None,
            preview_mesh::TARGET_TRIANGLES,
        ))
    })
}

fn preview_mesh_encode(env: &Env) -> Run {
    let built = preview_mesh::build(&load_mesh(env), None, preview_mesh::TARGET_TRIANGLES);
    Box::new(move || Box::new(preview_mesh::encode(&built)))
}

fn hash_file(env: &Env) -> Run {
    let (path, strict) = (env.path.clone(), env.strict);
    Box::new(move || Box::new(check(strict, hash::hash_file(&path))))
}

fn archive_list(env: &Env) -> Run {
    let (path, strict) = (env.path.clone(), env.strict);
    Box::new(move || Box::new(check(strict, archive::list(&path))))
}

/// Removes the folder an extraction wrote when dropped.
struct Extracted(PathBuf);

impl Drop for Extracted {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn archive_extract(env: &Env) -> Run {
    let (path, scratch, strict) = (env.path.clone(), env.scratch.clone(), env.strict);
    let mut n = 0;
    Box::new(move || -> Output {
        n += 1;
        let dest = scratch.join(format!("out-{n}"));
        let result = archive::extract(
            &path,
            &dest,
            archive::Limits::default(),
            &mut HashSet::new(),
            &DiskGuard::new(0),
        );
        check(strict, result);
        Box::new(Extracted(dest))
    })
}

// ---------- LIMA_BENCH_CORPUS ----------

/// Real files from the folder in `LIMA_BENCH_CORPUS` (if set), under ids like
/// `indexer/thumbnail/corpus:photos/a.jpg`. Images get a thumbnail, models a mesh and a preview,
/// zips a list and an extract (`archive/list-corpus:...`), and every file a hash.
fn corpus() -> Vec<Case> {
    let Some(root) = std::env::var_os("LIMA_BENCH_CORPUS").map(PathBuf::from) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    walk(&root, &mut files);
    files.sort();
    let mut cases = Vec::new();
    for file in files {
        let rel = file
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let ext = file
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let mut add = |area: &str, prefix: &str, setup: fn(&Env) -> Run| {
            cases.push(Case {
                id: format!("indexer/{area}/{prefix}corpus:{rel}"),
                input: Input::File(file.clone()),
                setup,
            });
        };
        match ext.as_str() {
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "tif" | "tiff" => {
                add("thumbnail", "", thumbnail)
            }
            "stl" | "obj" | "3mf" => {
                add("mesh", "", mesh);
                add("preview", "", preview);
            }
            "zip" => {
                add("archive", "list-", archive_list);
                add("archive", "extract-", archive_extract);
            }
            _ => {}
        }
        add("hash", "", hash_file);
    }
    cases
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}
