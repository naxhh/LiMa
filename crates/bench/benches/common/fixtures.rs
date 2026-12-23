//! Fixture storage and the deterministic data generators (fixed seed, no randomness).

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use super::Fixture;

/// Bump when a generator changes, so cached fixtures are rebuilt.
const VERSION: &str = "v1";

/// `LIMA_BENCH_FIXTURES` (set by scripts/bench.sh), else `target/bench-fixtures`.
fn dir() -> PathBuf {
    let base = std::env::var_os("LIMA_BENCH_FIXTURES")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/bench-fixtures")
        });
    base.join(VERSION)
}

/// The path of `fixture`, generating it first if it is not there yet.
pub fn materialize(fixture: &Fixture) -> PathBuf {
    let path = dir().join(fixture.name);
    if path.exists() {
        return path;
    }
    eprintln!("generating fixture {} ...", fixture.name);
    fs::create_dir_all(dir()).unwrap();
    // Built under another name and renamed, so a half written file is never used.
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    (fixture.build)(&tmp);
    fs::rename(&tmp, &path).unwrap();
    path
}

/// xorshift64*: small, fast, and the same on every machine.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

fn create(path: &Path) -> BufWriter<File> {
    BufWriter::with_capacity(1 << 20, File::create(path).unwrap())
}

// ---------- images ----------

/// A smooth colourful pattern with a little noise on top, so it compresses like a photo does.
fn photo(width: u32, height: u32) -> Vec<u8> {
    let mut rng = Rng::new(0x5EED_0001);
    let col = |t: f32, k: f32, p: f32| 120.0 + 100.0 * (t * k + p).sin();
    let xs: Vec<[f32; 3]> = (0..width)
        .map(|x| {
            let t = x as f32 / width as f32;
            [col(t, 9.0, 0.0), col(t, 3.0, 1.0), col(t, 5.0, 2.0)]
        })
        .collect();
    let ys: Vec<[f32; 3]> = (0..height)
        .map(|y| {
            let t = y as f32 / height as f32;
            [col(t, 4.0, 0.5), col(t, 11.0, 1.5), col(t, 2.0, 2.5)]
        })
        .collect();
    let mut buf = Vec::with_capacity(width as usize * height as usize * 3);
    for y in ys.iter() {
        for x in xs.iter() {
            let noise = (rng.next_u64() >> 59) as f32 - 16.0;
            for c in 0..3 {
                buf.push(((x[c] + y[c]) / 2.0 + noise).clamp(0.0, 255.0) as u8);
            }
        }
    }
    buf
}

fn jpeg(path: &Path, width: u16, height: u16, progressive: bool) {
    let mut encoder = jpeg_encoder::Encoder::new_file(path, 85).unwrap();
    encoder.set_progressive(progressive);
    encoder
        .encode(
            &photo(width.into(), height.into()),
            width,
            height,
            jpeg_encoder::ColorType::Rgb,
        )
        .unwrap();
}

/// 6000 x 4000.
pub fn jpeg_24mp_progressive(path: &Path) {
    jpeg(path, 6000, 4000, true);
}

/// 5616 x 3744.
pub fn jpeg_21mp_baseline(path: &Path) {
    jpeg(path, 5616, 3744, false);
}

/// 4000 x 3000.
pub fn png_12mp(path: &Path) {
    image::save_buffer_with_format(
        path,
        &photo(4000, 3000),
        4000,
        3000,
        image::ExtendedColorType::Rgb8,
        image::ImageFormat::Png,
    )
    .unwrap();
}

// ---------- meshes ----------

/// A rippled surface over a grid: shared vertices and exactly `tris` triangles.
fn surface(tris: usize) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let side = ((tris / 2) as f64).sqrt().ceil() as usize + 1;
    let mut rng = Rng::new(0x5EED_0002);
    let mut vertices = Vec::with_capacity(side * side);
    for y in 0..side {
        for x in 0..side {
            let (fx, fy) = (x as f32 * 0.1, y as f32 * 0.1);
            let bump = (rng.next_u64() >> 58) as f32 * 0.002;
            vertices.push([fx, fy, 5.0 * (fx * 0.2).sin() * (fy * 0.17).cos() + bump]);
        }
    }
    let mut faces = Vec::with_capacity(tris);
    'grid: for y in 0..side - 1 {
        for x in 0..side - 1 {
            let a = (y * side + x) as u32;
            let (b, c, d) = (a + 1, a + side as u32, a + side as u32 + 1);
            for face in [[a, b, d], [a, d, c]] {
                if faces.len() == tris {
                    break 'grid;
                }
                faces.push(face);
            }
        }
    }
    (vertices, faces)
}

/// Binary STL.
pub fn stl(path: &Path, tris: usize) {
    let (vertices, faces) = surface(tris);
    let mut out = create(path);
    out.write_all(&[0u8; 80]).unwrap();
    out.write_all(&(faces.len() as u32).to_le_bytes()).unwrap();
    for face in &faces {
        out.write_all(&[0u8; 12]).unwrap(); // normal, unused
        for &i in face {
            for v in vertices[i as usize] {
                out.write_all(&v.to_le_bytes()).unwrap();
            }
        }
        out.write_all(&[0u8; 2]).unwrap();
    }
    out.flush().unwrap();
}

pub fn obj(path: &Path, tris: usize) {
    let (vertices, faces) = surface(tris);
    let mut out = create(path);
    for v in &vertices {
        writeln!(out, "v {:.4} {:.4} {:.4}", v[0], v[1], v[2]).unwrap();
    }
    for f in &faces {
        writeln!(out, "f {} {} {}", f[0] + 1, f[1] + 1, f[2] + 1).unwrap();
    }
    out.flush().unwrap();
}

/// A 3MF the way a slicer writes a dense one: the mesh as XML, with no embedded picture, so the
/// preview has to render it.
pub fn threemf(path: &Path, tris: usize) {
    let (vertices, faces) = surface(tris);
    let mut zip = zip::ZipWriter::new(create(path));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .compression_level(Some(1));
    zip.start_file("[Content_Types].xml", options).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>"#,
    )
    .unwrap();
    zip.start_file("3D/3dmodel.model", options).unwrap();
    let mut xml = BufWriter::new(&mut zip);
    writeln!(xml, r#"<?xml version="1.0" encoding="UTF-8"?><model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources><object id="1" type="model"><mesh><vertices>"#).unwrap();
    for v in &vertices {
        writeln!(
            xml,
            r#"<vertex x="{:.4}" y="{:.4}" z="{:.4}"/>"#,
            v[0], v[1], v[2]
        )
        .unwrap();
    }
    writeln!(xml, "</vertices><triangles>").unwrap();
    for f in &faces {
        writeln!(
            xml,
            r#"<triangle v1="{}" v2="{}" v3="{}"/>"#,
            f[0], f[1], f[2]
        )
        .unwrap();
    }
    writeln!(
        xml,
        r#"</triangles></mesh></object></resources><build><item objectid="1"/></build></model>"#
    )
    .unwrap();
    xml.flush().unwrap();
    drop(xml);
    zip.finish().unwrap().flush().unwrap();
}

pub fn stl_1m(path: &Path) {
    stl(path, 1_000_000);
}
pub fn obj_1m(path: &Path) {
    obj(path, 1_000_000);
}
pub fn threemf_1m(path: &Path) {
    threemf(path, 1_000_000);
}
pub fn threemf_4m(path: &Path) {
    threemf(path, 4_000_000);
}

// ---------- hashing and archives ----------

/// 128 MiB of noise.
pub fn blob_128mib(path: &Path) {
    let mut rng = Rng::new(0x5EED_0003);
    let mut out = create(path);
    for _ in 0..(128 << 20) / 8 {
        out.write_all(&rng.next_u64().to_le_bytes()).unwrap();
    }
    out.flush().unwrap();
}

pub const ZIP_ENTRIES: usize = 2_000;

/// A zip of 2,000 small text-like files in folders, about 16 MB unpacked.
pub fn zip_2000_entries(path: &Path) {
    let mut rng = Rng::new(0x5EED_0004);
    let mut zip = zip::ZipWriter::new(create(path));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for i in 0..ZIP_ENTRIES {
        zip.start_file(format!("parts/set-{:02}/model-{i:04}.stl", i % 25), options)
            .unwrap();
        let text: Vec<u8> = (0..8192)
            .map(|_| b"0123456789 \n"[(rng.next_u64() >> 60) as usize % 12])
            .collect();
        zip.write_all(&text).unwrap();
    }
    zip.finish().unwrap().flush().unwrap();
}

// ---------- a library and a database ----------

const ADJECTIVES: [&str; 20] = [
    "articulated",
    "tiny",
    "modular",
    "foldable",
    "stackable",
    "flexible",
    "spiral",
    "hollow",
    "vintage",
    "parametric",
    "snap-fit",
    "magnetic",
    "rustic",
    "compact",
    "ornate",
    "minimal",
    "giant",
    "wall-mounted",
    "print-in-place",
    "low-poly",
];
const NOUNS: [&str; 30] = [
    "dragon",
    "benchy",
    "bracket",
    "vase",
    "organizer",
    "stand",
    "hook",
    "gear",
    "box",
    "clip",
    "holder",
    "lamp",
    "planter",
    "mount",
    "adapter",
    "tray",
    "knob",
    "hinge",
    "figure",
    "cable",
    "spool",
    "case",
    "cover",
    "handle",
    "wheel",
    "gauge",
    "bin",
    "drawer",
    "tool",
    "puzzle",
];

fn project_name(rng: &mut Rng, i: usize) -> String {
    let adjective = ADJECTIVES[rng.next_u64() as usize % ADJECTIVES.len()];
    let noun = NOUNS[(rng.next_u64() >> 8) as usize % NOUNS.len()];
    format!("{adjective} {noun} {i:04}")
}

pub const LIBRARY_PROJECTS: usize = 1_000;

/// A library folder of 1,000 project folders with 5 small files each: two CAD models (STEP files
/// have no preview to render, so the scan does not spend its time on what the `indexer/preview`
/// cases measure), one in a subfolder, a cover picture and two text files. About 5 MB.
pub fn library_1000_projects(path: &Path) {
    let mut rng = Rng::new(0x5EED_0005);
    for i in 0..LIBRARY_PROJECTS {
        let name = project_name(&mut rng, i);
        let dir = path.join(&name);
        fs::create_dir_all(dir.join("parts")).unwrap();
        let step =
            format!("ISO-10303-21;\nHEADER;\nFILE_NAME('{name}');\nENDSEC;\n").repeat(10 + i % 40);
        fs::write(dir.join(format!("{name}.step")), &step).unwrap();
        fs::write(dir.join("parts/support.step"), &step[..step.len() / 2]).unwrap();
        let (width, height) = (48 + (i % 16) as u32, 32);
        image::save_buffer_with_format(
            dir.join("cover.png"),
            &photo(width, height),
            width,
            height,
            image::ExtendedColorType::Rgb8,
            image::ImageFormat::Png,
        )
        .unwrap();
        let readme =
            format!("# {name}\n\nPrint at 0.2 mm, no supports needed.\n").repeat(1 + i % 8);
        fs::write(dir.join("README.md"), readme).unwrap();
        fs::write(
            dir.join("notes.txt"),
            format!("{name}\n").repeat(1 + i % 20),
        )
        .unwrap();
    }
}

/// Projects in [`library_mesh_heavy`]: more than the scan has thumbnail workers on most machines.
pub const MESH_LIBRARY_PROJECTS: usize = 16;

/// A library of 16 projects that each hold one dense 3MF (1M triangles, the way a slicer writes
/// it), so the scan renders many big meshes at the same time. The projects share one file by
/// hard link, so the folder costs 16 MB, not 256.
pub fn library_mesh_heavy(path: &Path) {
    fs::create_dir_all(path).unwrap();
    // Hidden, so the scan does not take it for a project.
    let source = path.join(".source.3mf");
    threemf(&source, 1_000_000);
    for i in 0..MESH_LIBRARY_PROJECTS {
        let dir = path.join(format!("dense model {i:02}"));
        fs::create_dir_all(&dir).unwrap();
        fs::hard_link(&source, dir.join("dense.3mf")).unwrap();
    }
}

pub const DB_PROJECTS: usize = 10_000;

/// A deterministic id, so the database is the same on every machine.
fn id(kind: u8, n: usize) -> String {
    format!("{kind:02x}000000-0000-4000-8000-{n:012x}")
}

/// A database (migrated) of 10,000 projects, each with 4 files, 1 to 4 tags out of 40 (`PLA` on
/// every third project) and 0 to 2 of 20 shared collections (`desk` among them).
pub fn projects_db_10k(path: &Path) {
    super::runtime().block_on(seed_projects(path, false));
}

/// The same database with every file hashed, as after a scan. The last 1,000 projects have the
/// very same model files as the first 1,000 (so there are 1,000 duplicate pairs to find); every
/// other file is unique.
pub fn projects_db_10k_hashed(path: &Path) {
    super::runtime().block_on(seed_projects(path, true));
}

/// A file hash for `content`: 64 hex digits, as the blake3 ones are.
fn hash_of(content: usize) -> String {
    format!("{content:064x}")
}

/// Projects `i` and `i + DUPLICATE_STRIDE` have the same models in the hashed database.
const DUPLICATE_STRIDE: usize = DB_PROJECTS - 1_000;

async fn seed_projects(path: &Path, hashed: bool) {
    let db = lima_db::Db::connect(&format!("sqlite:{}?mode=rwc", path.display()))
        .await
        .unwrap();
    db.migrate().await.unwrap();
    let pool = db.pool();
    let owner: String = sqlx::query_scalar("SELECT id FROM users WHERE username = 'admin'")
        .fetch_one(pool)
        .await
        .unwrap();
    let at = |secs: usize| {
        let (day, rest) = (1 + secs / 86_400, secs % 86_400);
        format!(
            "2026-03-{day:02}T{:02}:{:02}:{:02}Z",
            rest / 3600,
            rest / 60 % 60,
            rest % 60
        )
    };
    let mut rng = Rng::new(0x5EED_0006);
    let mut tx = pool.begin().await.unwrap();

    let tags: Vec<String> = (0..40)
        .map(|t| {
            if t == 0 {
                "PLA".to_string()
            } else {
                format!("{}-{t}", NOUNS[t % NOUNS.len()])
            }
        })
        .collect();
    for (t, name) in tags.iter().enumerate() {
        sqlx::query("INSERT INTO tags (id, name, color, created_at, updated_at) VALUES (?1, ?2, '#3366cc', ?3, ?3)")
            .bind(id(1, t))
            .bind(name)
            .bind(at(0))
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    let collections: Vec<String> = (0..20)
        .map(|c| {
            if c == 0 {
                "desk".to_string()
            } else {
                format!("shelf {c}")
            }
        })
        .collect();
    for (c, name) in collections.iter().enumerate() {
        sqlx::query("INSERT INTO collections (id, name, owner_id, visibility, created_at, updated_at) VALUES (?1, ?2, ?3, 'shared', ?4, ?4)")
            .bind(id(2, c))
            .bind(name)
            .bind(&owner)
            .bind(at(0))
            .execute(&mut *tx)
            .await
            .unwrap();
    }

    for i in 0..DB_PROJECTS {
        let name = project_name(&mut rng, i);
        let (project, stamp) = (id(3, i), at(i * 37));
        sqlx::query("INSERT INTO projects (id, folder_path, name, main_image_id, created_at, updated_at) VALUES (?1, ?2, ?2, ?3, ?4, ?4)")
            .bind(&project)
            .bind(&name)
            .bind(id(4, i * 4))
            .bind(&stamp)
            .execute(&mut *tx)
            .await
            .unwrap();
        let files = [
            ("cover.png", "image"),
            ("model.step", "model"),
            ("parts/support.step", "model"),
            ("README.md", "other"),
        ];
        for (f, (file, kind)) in files.into_iter().enumerate() {
            // Models repeat every DUPLICATE_STRIDE projects; the rest is unique to the project.
            let content = match kind {
                "model" => (f * 1_000_000) + i % DUPLICATE_STRIDE,
                _ => (f * 1_000_000) + 100_000_000 + i,
            };
            sqlx::query("INSERT INTO assets (id, project_id, file_path, kind, size_bytes, mtime, file_hash, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?6, ?6)")
                .bind(id(4, i * 4 + f))
                .bind(&project)
                .bind(file)
                .bind(kind)
                .bind(1_000 + (rng.next_u64() % 5_000_000) as i64)
                .bind(&stamp)
                .bind(hashed.then(|| hash_of(content)))
                .execute(&mut *tx)
                .await
                .unwrap();
        }
        let mut picked: Vec<usize> = (0..1 + rng.next_u64() as usize % 4)
            .map(|_| rng.next_u64() as usize % tags.len())
            .collect();
        if i % 3 == 0 {
            picked.push(0);
        }
        picked.sort();
        picked.dedup();
        for t in picked {
            sqlx::query("INSERT INTO project_tags (project_id, tag_id) VALUES (?1, ?2)")
                .bind(&project)
                .bind(id(1, t))
                .execute(&mut *tx)
                .await
                .unwrap();
        }
        let mut held: Vec<usize> = (0..rng.next_u64() as usize % 3)
            .map(|_| rng.next_u64() as usize % collections.len())
            .collect();
        held.sort();
        held.dedup();
        for c in held {
            sqlx::query("INSERT INTO collection_projects (collection_id, project_id, created_at) VALUES (?1, ?2, ?3)")
                .bind(id(2, c))
                .bind(&project)
                .bind(&stamp)
                .execute(&mut *tx)
                .await
                .unwrap();
        }
    }
    tx.commit().await.unwrap();
    // Closing the last connection folds the write-ahead log back into the one file.
    pool.close().await;
}
