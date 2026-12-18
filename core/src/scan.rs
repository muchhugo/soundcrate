//! Walks a folder on disk and brings the library up to date with it. Only
//! files that are new or whose size or modified time changed are read, so a
//! rescan of a large, unchanged library takes a moment.

use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, Instant, UNIX_EPOCH};

use anyhow::{Context, Result};

use crate::covers::is_image;
use crate::db::{Library, NewFile};
use crate::packs::Tree;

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
    /// Samples that went into another pack once the whole folder was seen.
    pub repacked: usize,
}

/// How far a scan has got, sent now and then while it runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScanProgress {
    /// Audio files seen so far.
    pub found: usize,
    /// Samples added to the library so far. When this grows, the list has
    /// new rows to show.
    pub added: usize,
}

/// New files are saved in parts of this size, or sooner when walking is slow,
/// so they show up while a big folder is still being walked.
const BATCH: usize = 500;
const BATCH_TIME: Duration = Duration::from_millis(1500);

pub fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO_EXTENSIONS.iter().any(|a| a.eq_ignore_ascii_case(e)))
}

/// Scans the folder `root_id` points at. New files are saved as they are
/// found, a part at a time, and `progress` is called after each part and every
/// few hundred files.
pub fn scan_root(
    lib: &mut Library,
    root_id: i64,
    progress: &mut dyn FnMut(ScanProgress),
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
    let mut added = Vec::new();
    let mut moved = 0;
    let mut changed_count = 0;
    let mut found = 0;
    let mut last_save = Instant::now();

    let save = |lib: &mut Library,
                new: &mut Vec<NewFile>,
                changed: &mut Vec<(i64, NewFile)>,
                seen: &mut Vec<i64>,
                added: &mut Vec<i64>|
     -> Result<(usize, usize)> {
        if new.is_empty() && changed.is_empty() {
            return Ok((0, 0));
        }
        let batch = lib.add_scanned(root_id, &root.name, new, changed)?;
        seen.extend(changed.iter().map(|(id, _)| *id));
        seen.extend(&batch.moved_ids);
        added.extend(&batch.added_ids);
        let n = changed.len();
        new.clear();
        changed.clear();
        Ok((batch.moved_ids.len(), n))
    };

    let mut tree = Tree::new();
    // Folders reached through a link, so a link that points back up doesn't
    // walk the same files forever.
    let real_root = root
        .path
        .canonicalize()
        .unwrap_or_else(|_| root.path.clone());
    let mut linked: HashSet<std::path::PathBuf> = HashSet::new();
    let mut stack = vec![root.path.clone()];
    while let Some(dir) = stack.pop() {
        // A partial walk cannot tell a missing sample from an unreadable folder.
        // Do not reconcile deletions or repack this root if the walk fails.
        let entries = std::fs::read_dir(&dir)
            .with_context(|| format!("could not read sample folder {}", dir.display()))?;
        for entry in entries {
            let entry =
                entry.with_context(|| format!("could not read an entry in {}", dir.display()))?;
            let name = entry.file_name();
            // The database stores UTF-8 paths. A lossy name can alias another file.
            let Some(name) = name.to_str() else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let ft = match entry.file_type() {
                Ok(ft) => ft,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                Err(err) => {
                    return Err(err).with_context(|| format!("could not read {}", path.display()));
                }
            };
            if ft.is_dir() {
                stack.push(path);
                continue;
            }
            if ft.is_symlink() && path.is_dir() {
                // A link to a folder somewhere else, as people use to keep
                // packs on another drive. Links into the library itself
                // would only find the same files twice.
                if let Ok(real) = path.canonicalize()
                    && !real.starts_with(&real_root)
                    && linked.insert(real)
                {
                    stack.push(path);
                }
                continue;
            }
            if !ft.is_file() && !ft.is_symlink() {
                continue;
            }
            if !is_audio(&path) && !is_image(&path) {
                continue;
            }
            let rel = path
                .strip_prefix(&root.path)?
                .to_str()
                .context("sample path is not UTF-8")?;
            #[cfg(windows)]
            let rel = rel.replace('\\', "/");
            #[cfg(not(windows))]
            let rel = rel.to_owned();
            let metadata = if ft.is_symlink() {
                std::fs::metadata(&path)
            } else {
                entry.metadata()
            };
            let meta = match metadata {
                Ok(meta) => meta,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                Err(err) => {
                    return Err(err).with_context(|| format!("could not read {}", path.display()));
                }
            };
            if !meta.is_file() {
                continue;
            }
            if !is_audio(&path) {
                if is_image(&path) {
                    tree.add_image(rel.rsplit_once('/').map_or("", |(d, _)| d));
                }
                continue;
            }
            found += 1;
            tree.add_audio(rel.rsplit_once('/').map_or("", |(d, _)| d));
            let size = meta.len() as i64;
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs() as i64);
            match known.get(&rel) {
                Some(&(id, s, m)) if s == size && m == mtime => seen.push(id),
                Some(&(id, _, _)) => {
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
            let pending = new.len() + changed.len();
            let due = pending >= BATCH || (pending > 0 && last_save.elapsed() >= BATCH_TIME);
            if due {
                let (m, c) = save(lib, &mut new, &mut changed, &mut seen, &mut added)?;
                moved += m;
                changed_count += c;
                last_save = Instant::now();
                progress(ScanProgress {
                    found,
                    added: added.len(),
                });
            } else if found % 250 == 0 {
                progress(ScanProgress {
                    found,
                    added: added.len(),
                });
            }
        }
    }
    let (m, c) = save(lib, &mut new, &mut changed, &mut seen, &mut added)?;
    moved += m;
    changed_count += c;
    progress(ScanProgress {
        found,
        added: added.len(),
    });
    // Only now that every folder is known can packs be told apart from the
    // folders that hold them.
    let repacked = lib.set_packs(root_id, &root.name, &tree.packs())?;
    let (gone, moved_late) = lib.finish_scan(root_id, &root.name, &seen, &added)?;
    Ok(ScanReport {
        found,
        added: added.len() - moved_late,
        moved: moved + moved_late,
        changed: changed_count,
        gone: gone.saturating_sub(moved_late),
        offline: false,
        repacked,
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

    #[test]
    fn a_folder_of_packs_becomes_many_packs() {
        let dir = tempfile::tempdir().unwrap();
        let files = [
            "Vendor/Oracle Pack/One Shots/Kicks/k.wav",
            "Vendor/Oracle Pack/Loops/l 140.wav",
            "Vendor/Nebula Kit/Snares/s.wav",
            "Vendor/Nebula Kit/808s/b.wav",
            "Funk BR/caixa.wav",
        ];
        for (i, f) in files.iter().enumerate() {
            let p = dir.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, format!("audio {i}")).unwrap();
        }
        std::fs::write(dir.path().join("Vendor/Oracle Pack/cover.jpg"), b"img").unwrap();
        let mut lib = Library::in_memory().unwrap();
        let root = lib.add_root(dir.path()).unwrap();
        let r = scan_root(&mut lib, root, &mut |_| {}).unwrap();
        assert!(r.repacked > 0);
        let names: Vec<String> = lib.packs().unwrap().into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["Funk BR", "Nebula Kit", "Oracle Pack"]);
        let oracle = lib
            .query(&Query {
                root: Some(root),
                pack: Some("Vendor/Oracle Pack".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(oracle.len(), 2);
        // A rescan keeps the packs it found.
        let again = scan_root(&mut lib, root, &mut |_| {}).unwrap();
        assert_eq!(again.repacked, 0);
        // A new file in a known folder goes straight into its pack.
        std::fs::write(dir.path().join("Vendor/Nebula Kit/Snares/s2.wav"), b"new").unwrap();
        scan_root(&mut lib, root, &mut |_| {}).unwrap();
        let nebula = lib
            .query(&Query {
                root: Some(root),
                pack: Some("Vendor/Nebula Kit".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(nebula.len(), 3);
    }

    #[cfg(unix)]
    #[test]
    fn follows_links_to_folders_elsewhere() {
        let lib_dir = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(elsewhere.path().join("Drums")).unwrap();
        std::fs::write(elsewhere.path().join("Drums/k.wav"), b"k").unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), lib_dir.path().join("External Pack")).unwrap();
        // A link back into the library is not walked twice.
        std::os::unix::fs::symlink(lib_dir.path(), lib_dir.path().join("loop")).unwrap();
        let mut lib = Library::in_memory().unwrap();
        let root = lib.add_root(lib_dir.path()).unwrap();
        let r = scan_root(&mut lib, root, &mut |_| {}).unwrap();
        assert_eq!(r.found, 1);
        assert_eq!(lib.packs().unwrap()[0].name, "External Pack");
    }

    #[cfg(unix)]
    #[test]
    fn preserves_utf8_filenames_without_aliasing_other_paths() {
        let dir = tempfile::tempdir().unwrap();
        let name = "Café\\drum.wav";
        std::fs::write(dir.path().join(name), b"good").unwrap();
        // The Mac volume rejects non-UTF-8 names before the scanner sees them.
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::ffi::OsStrExt;
            let unrepresentable = std::ffi::OsStr::from_bytes(b"sample-\xff.wav");
            std::fs::write(dir.path().join(unrepresentable), b"other").unwrap();
        }
        let mut lib = Library::in_memory().unwrap();
        let root = lib.add_root(dir.path()).unwrap();
        let r = scan_root(&mut lib, root, &mut |_| {}).unwrap();
        assert_eq!(r.found, 1);
        let rows = lib.query(&Query::default()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].path, dir.path().canonicalize().unwrap().join(name));
    }

    #[test]
    fn big_folders_show_up_while_scanning() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..(BATCH * 2 + 10) {
            std::fs::write(dir.path().join(format!("hit {i}.wav")), format!("{i}")).unwrap();
        }
        let db = tempfile::tempdir().unwrap();
        let db = db.path().join("library.db");
        let mut lib = Library::open(&db).unwrap();
        let root = lib.add_root(dir.path()).unwrap();
        // The window reads the library on its own connection while the scan
        // writes.
        let window = Library::open(&db).unwrap();
        let mut seen_mid_scan = Vec::new();
        let mut last = ScanProgress::default();
        let r = scan_root(&mut lib, root, &mut |p| {
            if p.added > last.added && p.found < BATCH * 2 + 10 {
                let rows = window.query(&Query::default()).unwrap();
                seen_mid_scan.push((p.added, rows.len()));
            }
            last = p;
        })
        .unwrap();
        assert_eq!((r.found, r.added), (BATCH * 2 + 10, BATCH * 2 + 10));
        assert_eq!(seen_mid_scan, vec![(BATCH, BATCH), (BATCH * 2, BATCH * 2)]);
        assert_eq!(last.added, BATCH * 2 + 10);
    }
}
