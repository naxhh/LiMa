//! JPEG thumbnails for image and model assets, stored under
//! `<thumbs_root>/<project_id>/<asset_id>.jpg` (served at `/media/thumbs`).
//! Models get their embedded 3MF picture or a render (see [`crate::model_thumbs`]).
//! All functions are blocking: call them through `spawn_blocking`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GrayImage, ImageDecoder, ImageFormat, ImageReader, RgbImage};

/// Longest side of a generated thumbnail, in pixels. Covers are shown up to ~380 CSS px,
/// and 1024 px keeps them sharp on HiDPI screens.
pub const THUMB_MAX_SIZE: u32 = 1024;
const JPEG_QUALITY: u8 = 88;

/// Bumped when the size or encoding changes, so a sync regenerates older thumbnails.
const FORMAT_VERSION: u32 = 2;
const VERSION_FILE: &str = ".format-version";

/// Memory the thumbnails being made at once may use together, in MiB, unless `LIMA_THUMBNAIL_MEMORY_MB`
/// says otherwise. One job may need more than this (a huge model): it then runs alone.
const DEFAULT_MEMORY_MIB: u32 = 512;

/// How much work thumbnails may do at once, shared by every scan and import in the process: one
/// job per core, and the jobs together within a memory budget. Cores alone are not enough: a
/// dense 3MF takes 100 to 250 MB to render, so a core's worth of them at once exhausts a small
/// server (12 such models scanned together peaked at 1.8 GB).
pub struct Limiter {
    workers: tokio::sync::Semaphore,
    /// One permit per MiB.
    memory: tokio::sync::Semaphore,
    budget_mib: u32,
}

static LIMITER: LazyLock<Limiter> = LazyLock::new(|| {
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get());
    let budget = std::env::var("LIMA_THUMBNAIL_MEMORY_MB")
        .ok()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .filter(|mb| *mb > 0)
        .unwrap_or(DEFAULT_MEMORY_MIB);
    Limiter::new(workers, budget)
});

impl Limiter {
    pub fn new(workers: usize, budget_mib: u32) -> Self {
        Self {
            workers: tokio::sync::Semaphore::new(workers.max(1)),
            memory: tokio::sync::Semaphore::new(budget_mib as usize),
            budget_mib,
        }
    }

    /// Runs `job` on a blocking thread once there are a free worker and enough of the memory
    /// budget for it to hold `bytes`. The memory is taken first, so a job waiting for it does not
    /// keep a worker idle.
    pub async fn run<T: Send + 'static>(
        &self,
        bytes: u64,
        job: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, tokio::task::JoinError> {
        let mib = (bytes / (1024 * 1024)).clamp(1, u64::from(self.budget_mib)) as u32;
        let _memory = self.memory.acquire_many(mib).await;
        let _worker = self.workers.acquire().await;
        tokio::task::spawn_blocking(job).await
    }
}

/// [`Limiter::run`] on the process-wide limiter. `bytes` is [`estimated_memory`] of the file.
pub async fn run_limited<T: Send + 'static>(
    bytes: u64,
    job: impl FnOnce() -> T + Send + 'static,
) -> Result<T, tokio::task::JoinError> {
    LIMITER.run(bytes, job).await
}

/// What making the thumbnail of `source` holds in memory at its peak, a little over. Measured
/// with the `indexer/thumbnail` and `indexer/preview` benchmarks, as a multiple of the file (a
/// mesh is held as triangles, and a 3MF is XML, so the file is the only cheap size to go by) or
/// of its pixels (4 bytes each: a progressive JPEG took 4.2, a PNG 3.3).
///
/// | file | heap at the peak | taken as |
/// |------|------------------|----------|
/// | binary STL, 48 MB | 98 MB | 3 x |
/// | OBJ, 34 MB | 100 MB | 3 x |
/// | 3MF, 16 MB (1M triangles) / 66 MB (4M) | 100 MB / 251 MB | 6 x |
pub fn estimated_memory(source: &Path) -> u64 {
    let size = fs::metadata(source).map_or(0, |m| m.len());
    let extension = source
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("3mf") => size * 6,
        Some("stl" | "obj") => size * 3,
        _ => image::image_dimensions(source)
            .map_or(size * 8, |(w, h)| u64::from(w) * u64::from(h) * 4),
    }
}

pub fn thumb_path(thumbs_root: &Path, project_id: &str, asset_id: &str) -> PathBuf {
    thumbs_root.join(project_id).join(format!("{asset_id}.jpg"))
}

/// Marker left when a model has no possible preview, so syncs don't retry it every time.
fn no_preview_marker(dest: &Path) -> PathBuf {
    dest.with_extension("none")
}

/// Whether `path` is the kind of asset that gets a thumbnail.
pub fn has_thumbnail(path: &Path, kind: &str) -> bool {
    kind == "image" || (kind == "model" && crate::model_thumbs::is_model(path))
}

/// Whether a thumbnail (or a recorded "no preview possible") already exists.
pub fn is_done(dest: &Path) -> bool {
    dest.exists() || no_preview_marker(dest).exists()
}

/// Whether stored thumbnails were made with an older format and should be regenerated.
pub fn needs_refresh(thumbs_root: &Path) -> bool {
    fs::read_to_string(thumbs_root.join(VERSION_FILE))
        .ok()
        .and_then(|v| v.trim().parse::<u32>().ok())
        != Some(FORMAT_VERSION)
}

/// Records that the stored thumbnails use the current format.
pub fn mark_refreshed(thumbs_root: &Path) -> io::Result<()> {
    fs::create_dir_all(thumbs_root)?;
    fs::write(
        thumbs_root.join(VERSION_FILE),
        format!("{FORMAT_VERSION}\n"),
    )
}

/// Thumbnail for any asset: images are downscaled, models get a preview.
/// A model that can't be previewed leaves a marker so it isn't retried until it changes.
pub fn generate_any(source: &Path, dest: &Path) -> Result<(), String> {
    if !crate::model_thumbs::is_model(source) {
        return generate(source, dest);
    }
    let _ = fs::remove_file(no_preview_marker(dest));
    match crate::model_thumbs::preview(source) {
        Ok(img) => write_jpeg(img, dest),
        Err(e) => {
            if let Some(dir) = dest.parent() {
                let _ = fs::create_dir_all(dir);
            }
            let _ = fs::write(no_preview_marker(dest), &e);
            Err(e)
        }
    }
}

/// Decodes `source` and writes a downscaled JPEG to `dest`. The write is atomic
/// (temp file + rename) so a half written thumbnail is never served.
pub fn generate(source: &Path, dest: &Path) -> Result<(), String> {
    let reader = ImageReader::open(source)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let is_jpeg = reader.format() == Some(ImageFormat::Jpeg);
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    // Phone photos are often stored sideways with an EXIF orientation tag.
    let orientation = decoder.orientation().map_err(|e| e.to_string())?;
    let (width, height) = decoder.dimensions();
    let scaled = if is_jpeg {
        shrink_large_jpeg(source, width, height)
    } else {
        None
    };
    let mut img = match scaled {
        Some(img) => img,
        None => DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?,
    };
    img.apply_orientation(orientation);
    write_jpeg(img, dest)
}

/// Thumbnail-sized version of a large JPEG, decoded at 1/4 or 1/8 of its size, which is much
/// cheaper than decoding every pixel. `None` means the caller should decode it in full: the
/// photo is too small to gain from this, or it's a kind of JPEG not handled here (CMYK, broken).
fn shrink_large_jpeg(source: &Path, width: u32, height: u32) -> Option<DynamicImage> {
    let longest = width.max(height);
    if longest <= 4 * THUMB_MAX_SIZE {
        return None;
    }
    let mut decoder = jpeg_decoder::Decoder::new(io::BufReader::new(fs::File::open(source).ok()?));
    // Picks the smallest scale that is still at least this big, so nothing is upscaled.
    let (w, h) = decoder
        .scale(THUMB_MAX_SIZE as u16, THUMB_MAX_SIZE as u16)
        .ok()?;
    let (w, h) = (u32::from(w), u32::from(h));
    let format = decoder.info()?.pixel_format;
    let img: DynamicImage = match format {
        jpeg_decoder::PixelFormat::RGB24 => {
            RgbImage::from_raw(w, h, decoder.decode().ok()?)?.into()
        }
        jpeg_decoder::PixelFormat::L8 => GrayImage::from_raw(w, h, decoder.decode().ok()?)?.into(),
        _ => return None,
    };
    // Sized from the original, as rounding the scaled size again could be off by a pixel.
    let ratio = f64::from(THUMB_MAX_SIZE) / f64::from(longest);
    let fit = |side: u32| ((f64::from(side) * ratio).round() as u32).max(1);
    // `thumbnail` aliases when the sizes are this close; a real filter doesn't.
    Some(img.resize_exact(fit(width), fit(height), FilterType::CatmullRom))
}

/// Downscales (never upscales) and writes `img` to `dest` as JPEG, atomically.
fn write_jpeg(img: DynamicImage, dest: &Path) -> Result<(), String> {
    // Only downscale; small images are kept at their size.
    let thumb = if img.width() > THUMB_MAX_SIZE || img.height() > THUMB_MAX_SIZE {
        img.thumbnail(THUMB_MAX_SIZE, THUMB_MAX_SIZE)
    } else {
        img
    };
    // JPEG has no alpha channel.
    let rgb = thumb.to_rgb8();

    let dir = dest.parent().ok_or("Thumbnail path has no parent")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;

    let tmp = dest.with_extension("jpg.tmp");
    let write = || -> Result<(), String> {
        let file = fs::File::create(&tmp).map_err(|e| e.to_string())?;
        let mut writer = io::BufWriter::new(file);
        JpegEncoder::new_with_quality(&mut writer, JPEG_QUALITY)
            .encode_image(&rgb)
            .map_err(|e| e.to_string())?;
        drop(writer);
        fs::rename(&tmp, dest).map_err(|e| e.to_string())
    };
    write().inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

/// Removes an asset thumbnail. Missing files are not an error.
pub fn remove_asset(thumbs_root: &Path, project_id: &str, asset_id: &str) -> io::Result<()> {
    let dest = thumb_path(thumbs_root, project_id, asset_id);
    ignore_missing(fs::remove_file(no_preview_marker(&dest)))?;
    ignore_missing(fs::remove_file(dest))
}

/// Removes every thumbnail of a project. Missing folders are not an error.
pub fn remove_project(thumbs_root: &Path, project_id: &str) -> io::Result<()> {
    ignore_missing(fs::remove_dir_all(thumbs_root.join(project_id)))
}

fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageEncoder;

    #[test]
    fn generates_downscaled_jpeg() {
        let dir = std::env::temp_dir().join(format!("lima-thumb-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("big.png");
        image::RgbaImage::from_pixel(2000, 1000, image::Rgba([200, 10, 10, 128]))
            .save(&src)
            .unwrap();

        let dest = thumb_path(&dir.join("thumbs"), "p1", "a1");
        generate(&src, &dest).unwrap();

        let thumb = image::open(&dest).unwrap();
        assert_eq!((thumb.width(), thumb.height()), (1024, 512));
        assert!(!dest.with_extension("jpg.tmp").exists());

        remove_project(&dir.join("thumbs"), "p1").unwrap();
        assert!(!dest.exists());
        remove_project(&dir.join("thumbs"), "p1").unwrap(); // idempotent
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn large_jpegs_match_a_full_decode() {
        let dir = std::env::temp_dir().join(format!("lima-thumb-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let (src, dest) = (dir.join("photo.png"), dir.join("out.jpg")); // wrong extension on purpose
        let photo: DynamicImage = RgbImage::from_fn(4501, 1003, |x, y| {
            image::Rgb([(x / 18) as u8, (y / 4) as u8, if x < 900 { 255 } else { 0 }])
        })
        .into();
        // TIFF header and a single Orientation entry: 6, rotate 90 degrees clockwise.
        let exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0".to_vec();

        for photo in [photo.clone(), photo.to_luma8().into()] {
            let mut encoder = JpegEncoder::new_with_quality(fs::File::create(&src).unwrap(), 90);
            encoder.set_exif_metadata(exif.clone()).unwrap();
            encoder.encode_image(&photo).unwrap();
            assert!(shrink_large_jpeg(&src, 4501, 1003).is_some());

            generate(&src, &dest).unwrap();
            let thumb = image::open(&dest).unwrap().to_rgb8();
            let expected = photo
                .rotate90()
                .thumbnail(THUMB_MAX_SIZE, THUMB_MAX_SIZE)
                .to_rgb8();
            assert_eq!(thumb.dimensions(), expected.dimensions());
            let diff: u64 = thumb
                .iter()
                .zip(expected.iter())
                .map(|(a, b)| u64::from(a.abs_diff(*b)))
                .sum();
            assert!(diff / (thumb.len() as u64) < 3, "mean difference too high");
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn asks_for_a_refresh_until_the_format_is_recorded() {
        let dir = std::env::temp_dir().join(format!("lima-thumb-version-{}", uuid::Uuid::new_v4()));
        assert!(needs_refresh(&dir), "no marker yet");
        mark_refreshed(&dir).unwrap();
        assert!(!needs_refresh(&dir));
        fs::write(dir.join(VERSION_FILE), "1\n").unwrap();
        assert!(needs_refresh(&dir), "an older format is stale");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_non_images() {
        let dir = std::env::temp_dir().join(format!("lima-thumb-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("fake.jpg");
        fs::write(&src, "not an image").unwrap();
        assert!(generate(&src, &dir.join("out.jpg")).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn estimates_what_a_thumbnail_needs() {
        let dir = std::env::temp_dir().join(format!("lima-thumb-est-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.3mf"), vec![0u8; 1000]).unwrap();
        fs::write(dir.join("a.stl"), vec![0u8; 1000]).unwrap();
        assert_eq!(estimated_memory(&dir.join("a.3mf")), 6000);
        assert_eq!(estimated_memory(&dir.join("a.stl")), 3000);
        image::RgbImage::new(200, 100)
            .save(dir.join("p.png"))
            .unwrap();
        assert_eq!(estimated_memory(&dir.join("p.png")), 200 * 100 * 4);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn jobs_that_do_not_fit_together_take_turns() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        // Four workers, but a budget that holds one 80 MiB job at a time.
        let limiter = Arc::new(Limiter::new(4, 100));
        let (running, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let tasks: Vec<_> = (0..6)
            .map(|_| {
                let (limiter, running, most) = (limiter.clone(), running.clone(), most.clone());
                tokio::spawn(async move {
                    limiter
                        .run(80 * 1024 * 1024, move || {
                            let now = running.fetch_add(1, SeqCst) + 1;
                            most.fetch_max(now, SeqCst);
                            std::thread::sleep(std::time::Duration::from_millis(20));
                            running.fetch_sub(1, SeqCst);
                        })
                        .await
                        .unwrap();
                })
            })
            .collect();
        for task in tasks {
            task.await.unwrap();
        }
        assert_eq!(most.load(SeqCst), 1);
    }

    #[tokio::test]
    async fn small_jobs_run_side_by_side_and_a_huge_one_still_runs() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        let limiter = Arc::new(Limiter::new(3, 100));
        let (running, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let tasks: Vec<_> = (0..3)
            .map(|_| {
                let (limiter, running, most) = (limiter.clone(), running.clone(), most.clone());
                tokio::spawn(async move {
                    limiter
                        .run(10 * 1024 * 1024, move || {
                            let now = running.fetch_add(1, SeqCst) + 1;
                            most.fetch_max(now, SeqCst);
                            std::thread::sleep(std::time::Duration::from_millis(100));
                            running.fetch_sub(1, SeqCst);
                        })
                        .await
                        .unwrap();
                })
            })
            .collect();
        for task in tasks {
            task.await.unwrap();
        }
        assert_eq!(most.load(SeqCst), 3);
        // Bigger than the whole budget: it is cut to the budget instead of waiting forever.
        assert_eq!(limiter.run(u64::MAX, || 7).await.unwrap(), 7);
    }
}
