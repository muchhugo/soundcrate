//! Walks a folder on disk and brings the library up to date with it. Only
//! files that are new or whose size or modified time changed are read, so a
//! rescan of a large, unchanged library takes a moment.

use std::path::Path;
use std::time::UNIX_EPOCH;

use anyhow::Result;

use crate::db::{Library, NewFile};

/// File types Soundcrate can play and analyze.
pub const AUDIO_EXTENSIONS: &[&str] = &["wav", "aif", "aiff", "flac", "mp3", "ogg", "m4a"];

/// What a scan did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScanReport {
    pub found: usize,
    pub added: usize,
    pub moved: usize,
    pub changed: usize,
    pub gone: usize,
    pub offline: bool,
}

pub fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO_EXTENSIONS.iter().any(|a| a.eq_ignore_ascii_case(e)))
}

/// Scans the folder `root_id` points at. `progress` is called now and then
/// with how many audio files have been seen so far.
pub fn scan_root(
    lib: &mut Library,
    root_id: i64,
    progress: &mut dyn FnMut(usize),
) -> Result<ScanReport> {
    let Some(root) = lib.roots()?.into_iter().find(|r| r.id == root_id) else {
        anyhow::bail!("folder {root_id} isn't in the library");
    };
    if !root.path.is_dir() {
        // An unplugged drive: keep everything, just hide it.
        lib.set_root_online(root_id, false)?;
        return Ok(ScanReport {
            offline: true,
            ..Default::default()
        });
    }
    if !root.online {
        lib.set_root_online(root_id, true)?;
    }
    let known = lib.known_files(root_id)?;
    let mut new = Vec::new();
    let mut changed = Vec::new();
    let mut seen = Vec::new();
    let mut found = 0;

    let mut stack = vec![root.path.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if ft.is_dir() {
                stack.push(path);
                continue;
            }
            if !is_audio(&path) {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            found += 1;
            if found % 500 == 0 {
                progress(found);
            }
            let rel = path
                .strip_prefix(&root.path)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let size = meta.len() as i64;
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs() as i64);
            match known.get(&rel) {
                Some(&(id, s, m)) if s == size && m == mtime => seen.push(id),
                Some(&(id, _, _)) => {
                    seen.push(id);
                    let fingerprint = fingerprint(&path, size).unwrap_or_default();
                    changed.push((
                        id,
                        NewFile {
                            rel_path: rel,
                            size,
                            mtime,
                            fingerprint,
                        },
                    ));
                }
                None => {
                    let fingerprint = fingerprint(&path, size).unwrap_or_default();
                    new.push(NewFile {
                        rel_path: rel,
                        size,
                        mtime,
                        fingerprint,
                    });
                }
            }
        }
    }
    progress(found);
    let (added, moved, changed, gone) =
        lib.apply_scan(root_id, &root.name, &new, &changed, &seen)?;
    Ok(ScanReport {
        found,
        added,
        moved,
        changed,
        gone,
        offline: false,
    })
}

/// A quick identity for a file's contents: its size and a hash of its first
/// and last 32 KB. Enough to recognise a file that was moved or renamed.
pub fn fingerprint(path: &Path, size: i64) -> Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    const CHUNK: u64 = 32 * 1024;
    let mut f = std::fs::File::open(path)?;
    let mut buf = Vec::with_capacity(2 * CHUNK as usize);
    (&mut f).take(CHUNK).read_to_end(&mut buf)?;
    let size_u = size.max(0) as u64;
    if size_u > 2 * CHUNK {
        f.seek(SeekFrom::Start(size_u - CHUNK))?;
        f.take(CHUNK).read_to_end(&mut buf)?;
    }
    Ok(format!("{:016x}", fnv1a(&buf) ^ size_u.rotate_left(32)))
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Query;

    #[test]
    fn scans_renames_and_unplugs() {
        let dir = tempfile::tempdir().unwrap();
        let pack = dir.path().join("Trap Pack");
        std::fs::create_dir_all(pack.join("Kicks")).unwrap();
        std::fs::write(pack.join("Kicks/Kick 1.wav"), b"kick-bytes").unwrap();
        std::fs::write(pack.join("Kicks/.hidden.wav"), b"x").unwrap();
        std::fs::write(pack.join("readme.txt"), b"x").unwrap();
        std::fs::write(pack.join("Snare.WAV"), b"snare-bytes").unwrap();

        let mut lib = Library::in_memory().unwrap();
        let root = lib.add_root(dir.path()).unwrap();
        let r = scan_root(&mut lib, root, &mut |_| {}).unwrap();
        assert_eq!((r.found, r.added), (2, 2));
        let again = scan_root(&mut lib, root, &mut |_| {}).unwrap();
        assert_eq!((again.added, again.changed, again.gone), (0, 0, 0));

        let kick = lib
            .query(&Query {
                text: "kick".into(),
                ..Default::default()
            })
            .unwrap()[0]
            .id;
        lib.set_favorite(kick, true).unwrap();
        std::fs::rename(pack.join("Kicks/Kick 1.wav"), pack.join("Boom.wav")).unwrap();
        let moved = scan_root(&mut lib, root, &mut |_| {}).unwrap();
        assert_eq!(moved.moved, 1);
        let row = lib.row(kick).unwrap().unwrap();
        assert_eq!(row.name, "Boom");
        assert!(row.favorite);

        drop(pack);
        let path = dir.path().to_path_buf();
        let moved_away = path.with_extension("unplugged");
        std::fs::rename(&path, &moved_away).unwrap();
        let off = scan_root(&mut lib, root, &mut |_| {}).unwrap();
        assert!(off.offline);
        assert!(lib.query(&Query::default()).unwrap().is_empty());
        std::fs::rename(&moved_away, &path).unwrap();
        scan_root(&mut lib, root, &mut |_| {}).unwrap();
        assert_eq!(lib.query(&Query::default()).unwrap().len(), 2);
        assert!(lib.row(kick).unwrap().unwrap().favorite);
    }
}
