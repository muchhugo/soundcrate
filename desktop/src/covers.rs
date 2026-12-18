//! Pack covers, shrunk to a small square once and kept in the data folder, so
//! a page of covers doesn't decode dozens of large images.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use soundcrate_core::covers::find_cover;
use soundcrate_core::db::Pack;

use crate::engine;

/// Side of a cover thumbnail, in pixels. Big enough for the pack page on a
/// retina screen.
const SIDE: u32 = 320;
const MAX_SOURCE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_SOURCE_SIDE: u32 = 8192;
const MAX_DECODE_BYTES: u64 = 64 * 1024 * 1024;

/// Packs are told apart by their library folder and their folder in it.
pub type PackKey = (i64, String);

pub fn key(p: &Pack) -> PackKey {
    (p.root_id, p.rel.clone())
}

fn cache_dir() -> PathBuf {
    engine::data_dir().join("covers")
}

/// A square thumbnail of `src`, made the first time and read from the cache
/// after that. A changed image gets a new thumbnail.
pub fn thumbnail(src: &Path) -> Option<PathBuf> {
    thumbnail_in(src, &cache_dir())
}

fn thumbnail_in(src: &Path, cache: &Path) -> Option<PathBuf> {
    let meta = std::fs::metadata(src).ok()?;
    if !meta.is_file() || meta.len() > MAX_SOURCE_BYTES {
        return None;
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let mut h = Sha256::new();
    h.update(src.to_string_lossy().as_bytes());
    h.update(mtime.to_le_bytes());
    h.update(meta.len().to_le_bytes());
    let name: String = h
        .finalize()
        .iter()
        .take(10)
        .map(|b| format!("{b:02x}"))
        .collect();
    let out = cache.join(format!("{name}.png"));
    if out.is_file() {
        return Some(out);
    }
    let mut reader = image::ImageReader::open(src)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    let img = reader.decode().ok()?;
    // Fill the square, cutting the longer side.
    let (w, h) = (img.width(), img.height());
    let side = w.min(h);
    if side == 0 {
        return None;
    }
    let square = img.crop_imm((w - side) / 2, (h - side) / 2, side, side);
    let small = square.resize_exact(SIDE, SIDE, image::imageops::FilterType::Lanczos3);
    std::fs::create_dir_all(cache).ok()?;
    // Written under another name first, so a half-written file is never read.
    let mut tmp = tempfile::NamedTempFile::new_in(cache).ok()?;
    image::DynamicImage::ImageRgb8(small.to_rgb8())
        .write_to(tmp.as_file_mut(), image::ImageFormat::Png)
        .ok()?;
    tmp.persist(&out).ok()?;
    Some(out)
}

/// The cover thumbnail of each pack, or `None` for a pack without one.
pub fn pack_covers(packs: &[Pack]) -> HashMap<PackKey, Option<PathBuf>> {
    packs
        .iter()
        .map(|p| {
            let thumb = find_cover(&p.dir, &p.name).and_then(|c| thumbnail(&c));
            (key(p), thumb)
        })
        .collect()
}

/// Up to two letters for a pack that has no cover: the first letter of the
/// first two words, or the first letter alone.
pub fn initials(name: &str) -> String {
    let mut out = String::new();
    for w in name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(2)
    {
        if let Some(c) = w.chars().next() {
            out.extend(c.to_uppercase());
        }
    }
    out
}

/// Picks one of `n` colours for a pack, the same one every time.
pub fn color_index(name: &str, n: usize) -> usize {
    let h = name.bytes().fold(2166136261u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(16777619)
    });
    h as usize % n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_take_two_words() {
        assert_eq!(initials("Funk BR Vol 2"), "FB");
        assert_eq!(initials("trap-essentials"), "TE");
        assert_eq!(initials("Lofi"), "L");
        assert_eq!(initials("808"), "8");
        assert_eq!(initials(""), "");
    }

    #[test]
    fn colour_is_stable() {
        assert_eq!(color_index("Funk BR", 6), color_index("Funk BR", 6));
        assert!(color_index("anything", 6) < 6);
    }

    #[test]
    fn skips_a_cover_outside_the_dimension_budget() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("covers");
        let src = dir.path().join("panorama.png");
        image::RgbImage::from_pixel(MAX_SOURCE_SIDE + 1, 8, image::Rgb([200, 120, 40]))
            .save(&src)
            .unwrap();
        assert!(thumbnail_in(&src, &cache).is_none());
        assert!(!cache.exists());
    }

    #[test]
    fn thumbnail_is_a_square() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("covers");
        let src = dir.path().join("cover.png");
        image::RgbImage::from_pixel(900, 600, image::Rgb([200, 120, 40]))
            .save(&src)
            .unwrap();
        let thumb = thumbnail_in(&src, &cache).unwrap();
        let img = image::open(&thumb).unwrap();
        assert_eq!((img.width(), img.height()), (SIDE, SIDE));
        // The second call reads the cache.
        assert_eq!(thumbnail_in(&src, &cache).unwrap(), thumb);
    }
}
