//! Finds the cover image a sample pack ships with. Packs from stores often
//! come with one next to the sounds, named `cover.jpg`, `artwork.png`, the
//! pack's own name, or put in an `Artwork` folder.

use std::path::{Path, PathBuf};

/// Image types a cover can be.
pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp"];

/// Words that mark a file or folder as the pack's art.
const COVER_WORDS: &[&str] = &[
    "cover", "artwork", "art", "folder", "front", "album", "capa", "portada",
];

pub fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| IMAGE_EXTENSIONS.iter().any(|a| a.eq_ignore_ascii_case(e)))
}

fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Images directly inside `dir`, hidden files left out, sorted by name.
fn images_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| is_image(p))
        .collect();
    out.sort();
    out
}

/// How much a file name sounds like the cover: higher is better.
fn score(path: &Path, pack: &str) -> u8 {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let w = words(&stem);
    if w.iter()
        .any(|w| w == "cover" || w == "capa" || w == "portada")
    {
        4
    } else if w.iter().any(|w| COVER_WORDS.contains(&w.as_str())) {
        3
    } else if !pack.is_empty() && normalize(&stem) == normalize(pack) {
        2
    } else {
        1
    }
}

/// The cover image of the pack in `dir`, if it has one. Looks at the images
/// in the folder itself first, then in a subfolder named like `Artwork` or
/// `Cover`. With several images, the one whose name says cover wins, then one
/// named after the pack, then the first by name.
pub fn find_cover(dir: &Path, pack: &str) -> Option<PathBuf> {
    let best = |imgs: Vec<PathBuf>| {
        imgs.into_iter()
            .map(|p| (score(&p, pack), p))
            // Highest score, then the first by name.
            .min_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)))
            .map(|(_, p)| p)
    };
    if let Some(p) = best(images_in(dir)) {
        return Some(p);
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return None;
    };
    let mut art_dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            words(&name)
                .iter()
                .any(|w| COVER_WORDS.contains(&w.as_str()) || w == "images" || w == "imagens")
        })
        .map(|e| e.path())
        .collect();
    art_dirs.sort();
    art_dirs.into_iter().find_map(|d| best(images_in(&d)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(p: &Path) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }

    #[test]
    fn no_images_no_cover() {
        let dir = tempfile::tempdir().unwrap();
        touch(&dir.path().join("Kicks/kick.wav"));
        assert_eq!(find_cover(dir.path(), "Pack"), None);
    }

    #[test]
    fn a_single_image_is_the_cover() {
        let dir = tempfile::tempdir().unwrap();
        touch(&dir.path().join("whatever.PNG"));
        touch(&dir.path().join("kick.wav"));
        assert_eq!(
            find_cover(dir.path(), "Pack"),
            Some(dir.path().join("whatever.PNG"))
        );
    }

    #[test]
    fn named_cover_wins_over_other_images() {
        let dir = tempfile::tempdir().unwrap();
        touch(&dir.path().join("a_screenshot.png"));
        touch(&dir.path().join("Trap Pack.jpg"));
        touch(&dir.path().join("Cover_Art.jpg"));
        assert_eq!(
            find_cover(dir.path(), "Trap Pack"),
            Some(dir.path().join("Cover_Art.jpg"))
        );
    }

    #[test]
    fn pack_name_beats_a_random_image() {
        let dir = tempfile::tempdir().unwrap();
        touch(&dir.path().join("a_screenshot.png"));
        touch(&dir.path().join("trap-pack.jpg"));
        assert_eq!(
            find_cover(dir.path(), "Trap Pack"),
            Some(dir.path().join("trap-pack.jpg"))
        );
    }

    #[test]
    fn looks_in_an_artwork_folder() {
        let dir = tempfile::tempdir().unwrap();
        touch(&dir.path().join("Drums/kick.wav"));
        touch(&dir.path().join("Drums/notes.png"));
        touch(&dir.path().join("Artwork/front.jpg"));
        assert_eq!(
            find_cover(dir.path(), "Pack"),
            Some(dir.path().join("Artwork/front.jpg"))
        );
    }

    #[test]
    fn hidden_files_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        touch(&dir.path().join("._cover.jpg"));
        assert_eq!(find_cover(dir.path(), "Pack"), None);
    }
}
