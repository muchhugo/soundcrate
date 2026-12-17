//! Finds the audio files under a folder.

use std::path::{Path, PathBuf};

use gpui::SharedString;

const AUDIO: &[&str] = &["wav", "aif", "aiff", "flac", "mp3", "ogg", "m4a"];

#[derive(Clone)]
pub struct Sample {
    pub path: PathBuf,
    pub name: SharedString,
    /// The folder it sits in, relative to the chosen one.
    pub folder: SharedString,
    /// The file type, shown in the first column.
    pub kind: SharedString,
}

/// Every audio file under `root`, sorted by folder and name. Hidden files and
/// folders (like macOS "._" files) are skipped.
pub fn audio_files(root: &Path) -> Vec<Sample> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                stack.push(path);
                continue;
            }
            let Some(ext) = path.extension().map(|e| e.to_string_lossy().to_lowercase()) else {
                continue;
            };
            if !AUDIO.contains(&ext.as_str()) {
                continue;
            }
            let folder = path
                .parent()
                .and_then(|p| p.strip_prefix(root).ok())
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            out.push(Sample {
                name: stem.into(),
                folder: folder.into(),
                kind: ext.to_uppercase().into(),
                path,
            });
        }
    }
    out.sort_by(|a, b| a.folder.cmp(&b.folder).then_with(|| a.name.cmp(&b.name)));
    out
}
