//! JPEG thumbnails for image and model assets, stored under
//! `<thumbs_root>/<project_id>/<asset_id>.jpg` (served at `/media/thumbs`).
//! Models get their embedded 3MF picture or a render (see [`crate::model_thumbs`]).
//! All functions are blocking: call them through `spawn_blocking`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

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
}
