//! The library: every sample Soundcrate knows about, kept in one SQLite file.
//!
//! Each descriptive field (instrument, loop or one shot, BPM, key, genre)
//! remembers where its value came from. A value only replaces another from the
//! same or a weaker source, so a user's correction is never undone by a rescan
//! and a clear file name beats a guess from the audio.

use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

use crate::analysis::Analysis;
use crate::tags::{self, Kind, NameTags};

/// Bump when the analysis changes, so old results are redone in the background.
pub const ANALYSIS_VERSION: i64 = 2;

/// Where a value came from, weakest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    /// Measured from the audio (BPM, key, loop or one shot).
    Dsp,
    /// Guessed by the classifier from similar sounds.
    Ai,
    /// Read from the file or folder name.
    Name,
    /// Set by the user.
    User,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Dsp => "dsp",
            Source::Ai => "ai",
            Source::Name => "name",
            Source::User => "user",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "dsp" => Source::Dsp,
            "ai" => Source::Ai,
            "name" => Source::Name,
            "user" => Source::User,
            _ => return None,
        })
    }

    fn rank(s: Option<&str>) -> i64 {
        s.and_then(Source::parse).map_or(-1, |s| s as i64)
    }
}

/// A folder the user added.
#[derive(Debug, Clone, PartialEq)]
pub struct Root {
    pub id: i64,
    pub path: PathBuf,
    pub name: String,
    /// False when the folder can't be found (an unplugged drive, say). Its
    /// samples stay in the library, hidden, until it comes back.
    pub online: bool,
    pub files: i64,
}

/// One sample as the list shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: i64,
    pub root_id: i64,
    pub path: PathBuf,
    pub name: String,
    /// Folders between the root and the file.
    pub folder: String,
    /// The pack's name, and its folder inside the library folder ("" when
    /// the library folder itself is the pack).
    pub pack: String,
    pub pack_dir: String,
    pub ext: String,
    pub instrument: Option<String>,
    pub instrument_src: Option<Source>,
    pub instrument_conf: Option<f32>,
    pub kind: Option<Kind>,
    pub bpm: Option<f32>,
    pub key: Option<(u8, bool)>,
    pub genre: Option<String>,
    pub genre_src: Option<Source>,
    pub root_note: Option<u8>,
    pub duration: Option<f32>,
    pub loudness: Option<f32>,
    pub brightness: Option<f32>,
    pub favorite: bool,
    pub analyzed: bool,
    pub size: i64,
    pub fingerprint: String,
}

/// How the list is sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Folder,
    Name,
    Bpm,
    Key,
    Duration,
    /// Loops first, then one shots.
    Kind,
    Recent,
    /// A shuffle that stays put while the list reloads; see `Query::shuffle`.
    Random,
}

/// What the list shows. Empty fields mean "any".
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Query {
    pub text: String,
    pub root: Option<i64>,
    pub instrument: Option<String>,
    pub kind: Option<Kind>,
    pub genre: Option<String>,
    /// A pack's folder inside the library folder; set `root` with it.
    pub pack: Option<String>,
    pub bpm_min: Option<f32>,
    pub bpm_max: Option<f32>,
    /// Matches this key and, when `compatible_keys` is set, its relative key
    /// too (A minor and C major share their notes).
    pub key: Option<(u8, bool)>,
    pub compatible_keys: bool,
    pub favorites: bool,
    pub collection: Option<i64>,
    pub sort: Sort,
    /// Turns the order around: Z to A, fastest first, oldest first.
    pub desc: bool,
    /// The seed for [`Sort::Random`], so the same shuffle comes back each
    /// time the list is read again.
    pub shuffle: u32,
    /// With a BPM range, also match samples at half or double that tempo,
    /// since a 70 BPM loop sits fine in a 140 BPM track.
    pub bpm_half_double: bool,
    pub limit: Option<usize>,
    /// Only these samples, as when ranking by similarity.
    pub ids: Option<Vec<i64>>,
}

/// A sample pack: a folder inside a library folder that [`crate::packs`]
/// found to be one, or the library folder itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Pack {
    pub root_id: i64,
    pub name: String,
    /// The pack's folder inside the library folder, "" for the library folder.
    pub rel: String,
    /// Where the pack's files are, to look for its cover.
    pub dir: PathBuf,
    pub files: i64,
    pub loops: i64,
    pub one_shots: i64,
}

/// A named list of samples the user made.
#[derive(Debug, Clone, PartialEq)]
pub struct Collection {
    pub id: i64,
    pub name: String,
    pub files: i64,
}

/// How far the background work has got.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stats {
    pub files: i64,
    pub analyzed: i64,
    pub embedded: i64,
}

pub struct Library {
    conn: Connection,
}

const SCHEMA: &str = r#"
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS roots (
    id INTEGER PRIMARY KEY,
    path TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    online INTEGER NOT NULL DEFAULT 1,
    added_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE TABLE IF NOT EXISTS files (
    id INTEGER PRIMARY KEY,
    root_id INTEGER NOT NULL REFERENCES roots(id) ON DELETE CASCADE,
    rel_path TEXT NOT NULL,
    name TEXT NOT NULL,
    folder TEXT NOT NULL,
    pack TEXT NOT NULL,
    pack_dir TEXT NOT NULL DEFAULT '',
    ext TEXT NOT NULL,
    size INTEGER NOT NULL,
    mtime INTEGER NOT NULL,
    fingerprint TEXT NOT NULL,
    missing INTEGER NOT NULL DEFAULT 0,
    added_at INTEGER NOT NULL DEFAULT (unixepoch()),
    instrument TEXT, instrument_src TEXT, instrument_conf REAL,
    kind TEXT, kind_src TEXT,
    bpm REAL, bpm_src TEXT,
    key_tonic INTEGER, key_minor INTEGER, key_src TEXT,
    genre TEXT, genre_src TEXT, genre_conf REAL,
    UNIQUE (root_id, rel_path)
);
CREATE INDEX IF NOT EXISTS files_fingerprint ON files (fingerprint);
CREATE TABLE IF NOT EXISTS duplicate_digests (
    file_id INTEGER PRIMARY KEY REFERENCES files(id) ON DELETE CASCADE,
    stamp TEXT NOT NULL,
    sha256 BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS analysis (
    file_id INTEGER PRIMARY KEY REFERENCES files(id) ON DELETE CASCADE,
    version INTEGER NOT NULL,
    data TEXT NOT NULL,
    duration REAL,
    root_note INTEGER,
    loudness REAL,
    brightness REAL,
    peaks BLOB
);
CREATE TABLE IF NOT EXISTS embeddings (
    file_id INTEGER PRIMARY KEY REFERENCES files(id) ON DELETE CASCADE,
    model TEXT NOT NULL,
    vector BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS favorites (
    file_id INTEGER PRIMARY KEY REFERENCES files(id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS collections (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE
);
CREATE TABLE IF NOT EXISTS collection_items (
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    PRIMARY KEY (collection_id, file_id)
);
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE VIRTUAL TABLE IF NOT EXISTS search USING fts5 (
    name, folder, tags,
    tokenize = 'unicode61 remove_diacritics 2'
);
"#;

const ROW_SELECT: &str = r#"
SELECT f.id, f.root_id, r.path, f.rel_path, f.name, f.folder, f.pack, f.ext,
       f.instrument, f.instrument_src, f.instrument_conf, f.kind, f.bpm,
       f.key_tonic, f.key_minor, f.genre, f.genre_src,
       a.root_note, a.duration, a.loudness, a.brightness,
       (fav.file_id IS NOT NULL), (a.file_id IS NOT NULL), f.size, f.fingerprint,
       f.pack_dir
FROM files f
JOIN roots r ON r.id = f.root_id
LEFT JOIN analysis a ON a.file_id = f.id
LEFT JOIN favorites fav ON fav.file_id = f.id
"#;

fn row_from(r: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    let root: String = r.get(2)?;
    let rel: String = r.get(3)?;
    let src = |s: Option<String>| s.as_deref().and_then(Source::parse);
    let tonic: Option<i64> = r.get(13)?;
    let minor: Option<bool> = r.get(14)?;
    Ok(Row {
        id: r.get(0)?,
        root_id: r.get(1)?,
        path: Path::new(&root).join(rel),
        name: r.get(4)?,
        folder: r.get(5)?,
        pack: r.get(6)?,
        pack_dir: r.get(25)?,
        ext: r.get(7)?,
        instrument: r.get(8)?,
        instrument_src: src(r.get(9)?),
        instrument_conf: r.get::<_, Option<f64>>(10)?.map(|v| v as f32),
        kind: r
            .get::<_, Option<String>>(11)?
            .as_deref()
            .and_then(Kind::parse),
        bpm: r.get::<_, Option<f64>>(12)?.map(|v| v as f32),
        key: tonic.map(|t| (t as u8, minor.unwrap_or(false))),
        genre: r.get(15)?,
        genre_src: src(r.get(16)?),
        root_note: r.get::<_, Option<i64>>(17)?.map(|v| v as u8),
        duration: r.get::<_, Option<f64>>(18)?.map(|v| v as f32),
        loudness: r.get::<_, Option<f64>>(19)?.map(|v| v as f32),
        brightness: r.get::<_, Option<f64>>(20)?.map(|v| v as f32),
        favorite: r.get(21)?,
        analyzed: r.get(22)?,
        size: r.get(23)?,
        fingerprint: r.get(24)?,
    })
}

/// What a scan found that wasn't there before.
#[derive(Debug, Clone)]
pub struct NewFile {
    pub rel_path: String,
    pub size: i64,
    pub mtime: i64,
    pub fingerprint: String,
}

/// Previously indexed metadata used to tell a changed sample from an unreadable one.
pub(crate) struct KnownFile {
    pub id: i64,
    pub size: i64,
    pub mtime: i64,
    pub missing: bool,
}

/// Why [`Library::add_root`] refused a folder, with the name of the library
/// folder it overlaps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RootOverlap {
    /// The new folder is inside this library folder.
    Inside(String),
    /// The new folder holds this library folder.
    Holds(String),
}

impl std::fmt::Display for RootOverlap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RootOverlap::Inside(n) => {
                write!(f, "this folder is already in the library, inside {n}")
            }
            RootOverlap::Holds(n) => {
                write!(f, "this folder holds {n}, which is already in the library")
            }
        }
    }
}

impl std::error::Error for RootOverlap {}

/// What [`Library::add_scanned`] did with one part of a scan.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ScanBatch {
    /// Samples added for new files.
    pub added_ids: Vec<i64>,
    /// Hidden samples that were found again under a new name.
    pub moved_ids: Vec<i64>,
}

impl Library {
    /// Opens (or creates) the library at `path`. Several connections may be
    /// open at once, one per background worker.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).ok();
        }
        let conn = Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
        Self::setup(conn)
    }

    /// A library that lives only in memory, for tests.
    pub fn in_memory() -> Result<Self> {
        Self::setup(Connection::open_in_memory()?)
    }

    fn setup(conn: Connection) -> Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.execute_batch(SCHEMA)?;
        migrate(&conn)?;
        Ok(Self { conn })
    }

    // ---- folders ----------------------------------------------------------

    pub fn add_root(&self, path: &Path) -> Result<i64> {
        let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        // A folder inside another one, or holding another one, would list
        // and analyse the same samples twice.
        for root in self.roots()? {
            if root.path == path {
                continue;
            }
            if path.starts_with(&root.path) {
                return Err(RootOverlap::Inside(root.name).into());
            }
            if root.path.starts_with(&path) {
                return Err(RootOverlap::Holds(root.name).into());
            }
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let p = path.to_str().context("sample folder path is not UTF-8")?;
        self.conn.execute(
            "INSERT INTO roots (path, name) VALUES (?1, ?2) ON CONFLICT(path) DO NOTHING",
            params![p, name],
        )?;
        Ok(self
            .conn
            .query_row("SELECT id FROM roots WHERE path = ?1", [p], |r| r.get(0))?)
    }

    /// Forgets a folder and everything Soundcrate knew about its samples.
    /// Nothing on disk is touched.
    pub fn remove_root(&mut self, id: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "DELETE FROM search WHERE rowid IN (SELECT id FROM files WHERE root_id = ?1)",
            [id],
        )?;
        tx.execute("DELETE FROM roots WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn roots(&self) -> Result<Vec<Root>> {
        let mut st = self.conn.prepare(
            "SELECT r.id, r.path, r.name, r.online,
                    (SELECT count(*) FROM files f WHERE f.root_id = r.id AND f.missing = 0)
             FROM roots r ORDER BY r.name COLLATE NOCASE",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Root {
                id: r.get(0)?,
                path: PathBuf::from(r.get::<_, String>(1)?),
                name: r.get(2)?,
                online: r.get(3)?,
                files: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_root_online(&self, id: i64, online: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE roots SET online = ?2 WHERE id = ?1",
            params![id, online],
        )?;
        Ok(())
    }

    // ---- scanning ---------------------------------------------------------

    /// The size and modified time of every file Soundcrate has seen under a
    /// folder, keyed by path inside it, so a scan only reads what changed.
    pub fn known_files(
        &self,
        root: i64,
    ) -> Result<std::collections::HashMap<String, (i64, i64, i64)>> {
        Ok(self
            .known_files_snapshot(root)?
            .into_iter()
            .map(|(path, file)| (path, (file.id, file.size, file.mtime)))
            .collect())
    }

    pub(crate) fn known_files_snapshot(
        &self,
        root: i64,
    ) -> Result<std::collections::HashMap<String, KnownFile>> {
        let mut st = self
            .conn
            .prepare("SELECT rel_path, id, size, mtime, missing FROM files WHERE root_id = ?1")?;
        let rows = st.query_map([root], |r| {
            Ok((
                r.get::<_, String>(0)?,
                KnownFile {
                    id: r.get(1)?,
                    size: r.get(2)?,
                    mtime: r.get(3)?,
                    missing: r.get(4)?,
                },
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Applies one scan of a folder in one go: [`Library::add_scanned`] and
    /// then [`Library::finish_scan`]. Returns (added, moved, changed, gone).
    pub fn apply_scan(
        &mut self,
        root: i64,
        root_name: &str,
        new: &[NewFile],
        changed: &[(i64, NewFile)],
        seen: &[i64],
    ) -> Result<(usize, usize, usize, usize)> {
        let batch = self.add_scanned(root, root_name, new, changed)?;
        let mut seen = seen.to_vec();
        seen.extend(changed.iter().map(|(id, _)| *id));
        seen.extend(&batch.moved_ids);
        let (gone, moved) = self.finish_scan(root, root_name, &seen, &batch.added_ids)?;
        Ok((
            batch.added_ids.len() - moved,
            batch.moved_ids.len() + moved,
            changed.len(),
            gone.saturating_sub(moved),
        ))
    }

    /// Adds part of a scan, so a big folder shows up while it is still being
    /// walked. New files are added, or recognised as moved when a hidden
    /// sample has the same fingerprint; changed files lose their old
    /// analysis. Files a scan didn't see are only dealt with by
    /// [`Library::finish_scan`].
    pub fn add_scanned(
        &mut self,
        root: i64,
        root_name: &str,
        new: &[NewFile],
        changed: &[(i64, NewFile)],
    ) -> Result<ScanBatch> {
        let tx = self.conn.transaction()?;
        let mut batch = ScanBatch::default();
        for f in new {
            if let Some(id) = moved_from(&tx, &f.fingerprint, f.size, &f.rel_path)? {
                move_file(&tx, id, root, root_name, &f.rel_path, f.mtime)?;
                batch.moved_ids.push(id);
            } else {
                let (name, folder, ext) = split_rel(&f.rel_path);
                let tags = tags::from_path(Path::new(&f.rel_path), root_name);
                let (pack, pack_dir) = pack_for(&tx, root, root_name, &folder)?;
                tx.execute(
                    "INSERT INTO files (root_id, rel_path, name, folder, pack, pack_dir, ext, size, mtime, fingerprint)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                     ON CONFLICT(root_id, rel_path) DO UPDATE SET missing = 0",
                    params![root, f.rel_path, name, folder, pack, pack_dir, ext, f.size, f.mtime, f.fingerprint],
                )?;
                let id = tx.query_row(
                    "SELECT id FROM files WHERE root_id = ?1 AND rel_path = ?2",
                    params![root, f.rel_path],
                    |r| r.get(0),
                )?;
                apply_name_tags(&tx, id, &tags)?;
                index_search(&tx, id)?;
                batch.added_ids.push(id);
            }
        }
        for (id, f) in changed {
            tx.execute(
                "UPDATE files SET size = ?2, mtime = ?3, fingerprint = ?4, missing = 0 WHERE id = ?1",
                params![id, f.size, f.mtime, f.fingerprint],
            )?;
            // The audio changed: verify, measure, and listen to it again.
            tx.execute("DELETE FROM duplicate_digests WHERE file_id = ?1", [id])?;
            tx.execute("DELETE FROM analysis WHERE file_id = ?1", [id])?;
            tx.execute("DELETE FROM embeddings WHERE file_id = ?1", [id])?;
            clear_source(&tx, *id, Source::Dsp)?;
            clear_source(&tx, *id, Source::Ai)?;
            index_search(&tx, *id)?;
        }
        tx.commit()?;
        Ok(batch)
    }

    /// Puts every file of a library folder in the pack [`crate::packs::Tree`]
    /// found for its folder: `folder -> pack folder`. Returns how many files
    /// changed pack.
    pub fn set_packs(
        &mut self,
        root: i64,
        root_name: &str,
        packs: &std::collections::HashMap<String, String>,
    ) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let mut changed = 0;
        {
            let mut st = tx.prepare(
                "UPDATE files SET pack = ?3, pack_dir = ?4
                 WHERE root_id = ?1 AND folder = ?2 AND (pack_dir <> ?4 OR pack <> ?3)",
            )?;
            for (folder, dir) in packs {
                let name = crate::packs::pack_name(dir, root_name);
                changed += st.execute(params![root, folder, name, dir])?;
            }
        }
        tx.commit()?;
        Ok(changed)
    }

    /// Ends a scan of a folder. `seen` holds every sample the scan found that
    /// was already in the library; `added` the ones it added. Samples not seen
    /// are hidden, so a move elsewhere can pick them up with their tags,
    /// favorites and analysis. A hidden sample whose file turned up under a new
    /// name in this same scan takes that file back, and the copy added for it
    /// is dropped. Returns (gone, moved).
    pub fn finish_scan(
        &mut self,
        root: i64,
        root_name: &str,
        seen: &[i64],
        added: &[i64],
    ) -> Result<(usize, usize)> {
        self.finish_scan_preserving(root, root_name, seen, added, &[])
    }

    /// Like finish_scan, but unobservable IDs retain their missing status.
    pub(crate) fn finish_scan_preserving(
        &mut self,
        root: i64,
        root_name: &str,
        seen: &[i64],
        added: &[i64],
        unobservable: &[i64],
    ) -> Result<(usize, usize)> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "CREATE TEMP TABLE IF NOT EXISTS seen (id INTEGER PRIMARY KEY, observed INTEGER NOT NULL)",
            [],
        )?;
        tx.execute("DELETE FROM temp.seen", [])?;
        {
            let mut ins =
                tx.prepare("INSERT OR IGNORE INTO temp.seen (id, observed) VALUES (?1, ?2)")?;
            for id in seen.iter().chain(added) {
                ins.execute(params![id, true])?;
            }
            for id in unobservable {
                ins.execute(params![id, false])?;
            }
        }
        let gone = tx.execute(
            "UPDATE files SET missing = 1
             WHERE root_id = ?1 AND missing = 0 AND id NOT IN (SELECT id FROM temp.seen)",
            [root],
        )?;
        tx.execute(
            "UPDATE files SET missing = 0 WHERE root_id = ?1 AND id IN
             (SELECT id FROM temp.seen WHERE observed = 1)",
            [root],
        )?;
        let mut moved = 0;
        if gone > 0 {
            for &new_id in added {
                let (rel, size, mtime, fp): (String, i64, i64, String) = tx.query_row(
                    "SELECT rel_path, size, mtime, fingerprint FROM files WHERE id = ?1",
                    [new_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )?;
                let Some(old) = moved_from(&tx, &fp, size, &rel)? else {
                    continue;
                };
                tx.execute("DELETE FROM search WHERE rowid = ?1", [new_id])?;
                tx.execute("DELETE FROM files WHERE id = ?1", [new_id])?;
                move_file(&tx, old, root, root_name, &rel, mtime)?;
                moved += 1;
            }
        }
        tx.commit()?;
        Ok((gone, moved))
    }

    /// Deletes samples that have been hidden since their files vanished, in
    /// folders that are online. Their tags and favorites go with them.
    pub fn purge_missing(&mut self) -> Result<usize> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "DELETE FROM search WHERE rowid IN (SELECT f.id FROM files f JOIN roots r ON r.id = f.root_id
             WHERE f.missing = 1 AND r.online = 1)",
            [],
        )?;
        let deleted = tx.execute(
            "DELETE FROM files WHERE missing = 1 AND root_id IN (SELECT id FROM roots WHERE online = 1)",
            [],
        )?;
        tx.commit()?;
        Ok(deleted)
    }

    // ---- reading ----------------------------------------------------------

    #[cfg(test)]
    pub(crate) fn conn_for_tests(&self) -> &Connection {
        &self.conn
    }

    pub fn query(&self, q: &Query) -> Result<Vec<Row>> {
        let (mut sql, args) = Self::query_sql(q, false);
        sql.push_str(&order_by(q));
        if let Some(l) = q.limit {
            sql.push_str(&format!(" LIMIT {l}"));
        }
        let mut st = self.conn.prepare(&sql)?;
        let rows = st.query_map(rusqlite::params_from_iter(args), row_from)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Unordered IDs of the entire matching set for ranking after filtering.
    pub fn matching_ids(&self, q: &Query) -> Result<std::collections::HashSet<i64>> {
        let (sql, args) = Self::query_sql(q, true);
        let mut st = self.conn.prepare(&sql)?;
        let rows = st.query_map(rusqlite::params_from_iter(args), |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn query_sql(q: &Query, ids_only: bool) -> (String, Vec<rusqlite::types::Value>) {
        let mut sql = if ids_only {
            String::from(
                "SELECT f.id FROM files f JOIN roots r ON r.id = f.root_id LEFT JOIN favorites fav ON fav.file_id = f.id",
            )
        } else {
            String::from(ROW_SELECT)
        };
        let mut wh: Vec<String> = vec!["f.missing = 0".into(), "r.online = 1".into()];
        let mut args: Vec<rusqlite::types::Value> = Vec::new();
        let arg = |v: rusqlite::types::Value, args: &mut Vec<rusqlite::types::Value>| {
            args.push(v);
            format!("?{}", args.len())
        };
        let fts = fts_query(&q.text);
        if let Some(m) = &fts {
            let p = arg(m.clone().into(), &mut args);
            wh.push(format!(
                "f.id IN (SELECT rowid FROM search WHERE search MATCH {p})"
            ));
        }
        if let Some(r) = q.root {
            let p = arg(r.into(), &mut args);
            wh.push(format!("f.root_id = {p}"));
        }
        if let Some(ids) = &q.ids {
            // Plain numbers, so no need for parameters.
            let list: Vec<String> = ids.iter().map(i64::to_string).collect();
            wh.push(format!("f.id IN ({})", list.join(",")));
        }
        if let Some(i) = &q.instrument {
            // "hat" also finds open and closed hats.
            let p = arg(i.clone().into(), &mut args);
            let p2 = arg(format!("{i}_%").into(), &mut args);
            wh.push(format!("(f.instrument = {p} OR f.instrument LIKE {p2})"));
        }
        if let Some(k) = q.kind {
            let p = arg(k.as_str().to_string().into(), &mut args);
            wh.push(format!("f.kind = {p}"));
        }
        if let Some(g) = &q.genre {
            let p = arg(g.clone().into(), &mut args);
            wh.push(format!("f.genre = {p}"));
        }
        if let Some(pk) = &q.pack {
            let p = arg(pk.clone().into(), &mut args);
            wh.push(format!("f.pack_dir = {p}"));
        }
        if q.bpm_min.is_some() || q.bpm_max.is_some() {
            let factors: &[f32] = if q.bpm_half_double {
                &[1.0, 0.5, 2.0]
            } else {
                &[1.0]
            };
            let mut any = Vec::new();
            for f in factors {
                let mut parts = Vec::new();
                if let Some(b) = q.bpm_min {
                    let p = arg(f64::from(b * f).into(), &mut args);
                    parts.push(format!("f.bpm >= {p}"));
                }
                if let Some(b) = q.bpm_max {
                    let p = arg(f64::from(b * f).into(), &mut args);
                    parts.push(format!("f.bpm <= {p}"));
                }
                any.push(format!("({})", parts.join(" AND ")));
            }
            wh.push(format!("({})", any.join(" OR ")));
        }
        if let Some((tonic, minor)) = q.key {
            let p1 = arg(i64::from(tonic).into(), &mut args);
            let p2 = arg(minor.into(), &mut args);
            let mut cond = format!("(f.key_tonic = {p1} AND f.key_minor = {p2})");
            if q.compatible_keys {
                let (rt, rm) = relative_key(tonic, minor);
                let p3 = arg(i64::from(rt).into(), &mut args);
                let p4 = arg(rm.into(), &mut args);
                cond = format!("({cond} OR (f.key_tonic = {p3} AND f.key_minor = {p4}))");
            }
            wh.push(cond);
        }
        if q.favorites {
            wh.push("fav.file_id IS NOT NULL".into());
        }
        if let Some(c) = q.collection {
            let p = arg(c.into(), &mut args);
            wh.push(format!(
                "f.id IN (SELECT file_id FROM collection_items WHERE collection_id = {p})"
            ));
        }
        sql.push_str(" WHERE ");
        sql.push_str(&wh.join(" AND "));
        (sql, args)
    }

    pub fn row(&self, id: i64) -> Result<Option<Row>> {
        let sql = format!("{ROW_SELECT} WHERE f.id = ?1");
        Ok(self.conn.query_row(&sql, [id], row_from).optional()?)
    }

    pub fn rows(&self, ids: &[i64]) -> Result<Vec<Row>> {
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(r) = self.row(*id)? {
                out.push(r);
            }
        }
        Ok(out)
    }

    /// Values that appear in a column, with how many visible samples have
    /// each, most common first. `column` is one of instrument, genre, pack.
    pub fn facet(&self, column: &str) -> Result<Vec<(String, i64)>> {
        self.facet_in(column, None)
    }

    /// Like [`Library::facet`], counting only one pack's samples when
    /// `pack` names its library folder and folder.
    pub fn facet_in(&self, column: &str, pack: Option<(i64, &str)>) -> Result<Vec<(String, i64)>> {
        let col = match column {
            "instrument" => "f.instrument",
            "genre" => "f.genre",
            "pack" => "f.pack",
            "kind" => "f.kind",
            _ => anyhow::bail!("unknown facet {column}"),
        };
        // One pack is read through its index. Written as "no pack, or this
        // pack" in one query, SQLite would read the whole table instead,
        // which a page of a pack in a big library felt.
        let mut st = self.conn.prepare(&facet_sql(col, pack.is_some()))?;
        let map = |r: &rusqlite::Row<'_>| Ok((r.get(0)?, r.get(1)?));
        let rows = match pack {
            Some((root, dir)) => st.query_map(rusqlite::params![root, dir], map)?,
            None => st.query_map([], map)?,
        };
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every pack with samples that can be seen, by name.
    pub fn packs(&self) -> Result<Vec<Pack>> {
        let mut st = self.conn.prepare(
            "SELECT f.root_id, max(f.pack), r.path, f.pack_dir, count(*),
                    sum(f.kind = 'loop'), sum(f.kind = 'oneshot')
             FROM files f JOIN roots r ON r.id = f.root_id
             WHERE f.missing = 0 AND r.online = 1
             GROUP BY f.root_id, f.pack_dir
             ORDER BY max(f.pack) COLLATE NOCASE, f.root_id, f.pack_dir",
        )?;
        let rows = st.query_map([], |r| {
            let name: String = r.get(1)?;
            let root = PathBuf::from(r.get::<_, String>(2)?);
            let rel: String = r.get(3)?;
            Ok(Pack {
                root_id: r.get(0)?,
                dir: if rel.is_empty() {
                    root
                } else {
                    root.join(&rel)
                },
                rel,
                name,
                files: r.get(4)?,
                loops: r.get::<_, Option<i64>>(5)?.unwrap_or(0),
                one_shots: r.get::<_, Option<i64>>(6)?.unwrap_or(0),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn stats(&self) -> Result<Stats> {
        Ok(self.conn.query_row(
            "SELECT count(*),
                    (SELECT count(*) FROM analysis a JOIN files f ON f.id = a.file_id
                     JOIN roots r ON r.id = f.root_id WHERE f.missing = 0 AND r.online = 1),
                    (SELECT count(*) FROM embeddings e JOIN files f ON f.id = e.file_id
                     JOIN roots r ON r.id = f.root_id WHERE f.missing = 0 AND r.online = 1)
             FROM files f JOIN roots r ON r.id = f.root_id WHERE f.missing = 0 AND r.online = 1",
            [],
            |r| {
                Ok(Stats {
                    files: r.get(0)?,
                    analyzed: r.get(1)?,
                    embedded: r.get(2)?,
                })
            },
        )?)
    }

    // ---- analysis ---------------------------------------------------------

    /// Samples that still need measuring, oldest first.
    pub fn pending_analysis(&self, limit: usize) -> Result<Vec<(i64, PathBuf)>> {
        self.pending(
            "SELECT f.id, r.path, f.rel_path FROM files f JOIN roots r ON r.id = f.root_id
             LEFT JOIN analysis a ON a.file_id = f.id
             WHERE f.missing = 0 AND r.online = 1 AND (a.file_id IS NULL OR a.version < ?1)
             ORDER BY a.file_id IS NOT NULL, f.id LIMIT ?2",
            params![ANALYSIS_VERSION, limit as i64],
        )
    }

    /// Like [`Library::pending_analysis`], but only samples after `after`, in
    /// id order. Walking the library this way reads each sample once a lap;
    /// asking from the start every time read the whole done part of a big
    /// library again for every small batch.
    pub fn pending_analysis_after(&self, limit: usize, after: i64) -> Result<Vec<(i64, PathBuf)>> {
        self.pending(
            "SELECT f.id, r.path, f.rel_path FROM files f JOIN roots r ON r.id = f.root_id
             LEFT JOIN analysis a ON a.file_id = f.id
             WHERE f.id > ?3 AND f.missing = 0 AND r.online = 1
               AND (a.file_id IS NULL OR a.version < ?1)
             ORDER BY f.id LIMIT ?2",
            params![ANALYSIS_VERSION, limit as i64, after],
        )
    }

    /// Like [`Library::pending_embeddings`], but only samples after `after`.
    pub fn pending_embeddings_after(
        &self,
        model: &str,
        limit: usize,
        after: i64,
    ) -> Result<Vec<(i64, PathBuf)>> {
        self.pending(
            "SELECT f.id, r.path, f.rel_path FROM files f JOIN roots r ON r.id = f.root_id
             LEFT JOIN embeddings e ON e.file_id = f.id
             WHERE f.id > ?3 AND f.missing = 0 AND r.online = 1
               AND (e.file_id IS NULL OR e.model <> ?1)
             ORDER BY f.id LIMIT ?2",
            params![model, limit as i64, after],
        )
    }

    fn pending(&self, sql: &str, p: impl rusqlite::Params) -> Result<Vec<(i64, PathBuf)>> {
        let mut st = self.conn.prepare(sql)?;
        let rows = st.query_map(p, |r| {
            let root: String = r.get(1)?;
            let rel: String = r.get(2)?;
            Ok((r.get(0)?, Path::new(&root).join(rel)))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Stores what the analysis measured and fills in loop or one shot, BPM
    /// and key where the name didn't say.
    pub fn save_analysis(&self, id: i64, a: &Analysis, peaks: &[(f32, f32)]) -> Result<()> {
        let blob = peaks_to_blob(peaks);
        self.conn.execute(
            "INSERT INTO analysis (file_id, version, data, duration, root_note, loudness, brightness, peaks)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(file_id) DO UPDATE SET version = ?2, data = ?3, duration = ?4,
                 root_note = ?5, loudness = ?6, brightness = ?7, peaks = ?8",
            params![
                id,
                ANALYSIS_VERSION,
                serde_json::to_string(a)?,
                a.duration_secs,
                a.root_note,
                a.loudness_lufs,
                a.brightness_hz,
                blob
            ],
        )?;
        // A tempo in the name says what length a loop of this sample would
        // have: a sound that is exactly that many bars long is most likely a
        // loop, and one that isn't, most likely not.
        let name_bpm: Option<f64> = self
            .conn
            .query_row(
                "SELECT bpm FROM files WHERE id = ?1 AND bpm_src IN ('name', 'user')",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        let mut score = a.loop_score;
        if let Some(b) = name_bpm
            && a.duration_secs >= 1.2
        {
            score += if crate::analysis::fits_bars(a.duration_secs, b as f32) {
                1.5
            } else {
                -1.0
            };
        }
        let is_loop = score > crate::analysis::LOOP_THRESHOLD;
        let kind = if is_loop { Kind::Loop } else { Kind::OneShot };
        set_kind(&self.conn, id, Some(kind), Source::Dsp)?;
        // A new measurement replaces the old one whole: a tempo or key the
        // last analysis found and this one doesn't must not stay behind.
        self.conn.execute(
            "UPDATE files SET
                bpm = CASE WHEN bpm_src = 'dsp' THEN NULL ELSE bpm END,
                bpm_src = CASE WHEN bpm_src = 'dsp' THEN NULL ELSE bpm_src END,
                key_tonic = CASE WHEN key_src = 'dsp' THEN NULL ELSE key_tonic END,
                key_minor = CASE WHEN key_src = 'dsp' THEN NULL ELSE key_minor END,
                key_src = CASE WHEN key_src = 'dsp' THEN NULL ELSE key_src END
             WHERE id = ?1",
            [id],
        )?;
        if a.is_loop
            && let Some(b) = a.bpm
        {
            set_bpm(&self.conn, id, Some(b), Source::Dsp)?;
        }
        let instrument: Option<String> = self
            .conn
            .query_row("SELECT instrument FROM files WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()?
            .flatten();
        let drum = instrument.as_deref().is_some_and(crate::tags::is_drum);
        if let Some(k) = &a.key {
            // Keys measured on drums are noise; only keep confident ones.
            if k.confidence >= 0.5 && !drum {
                set_key(&self.conn, id, Some((k.tonic, k.minor)), Source::Dsp)?;
            }
        }
        index_search(&self.conn, id)?;
        Ok(())
    }

    /// Marks a file as measured even though it couldn't be read, so the queue
    /// doesn't try it forever.
    pub fn save_unreadable(&self, id: i64) -> Result<()> {
        self.conn.execute(
            "INSERT INTO analysis (file_id, version, data) VALUES (?1, ?2, 'null')
             ON CONFLICT(file_id) DO UPDATE SET version = ?2, data = 'null'",
            params![id, ANALYSIS_VERSION],
        )?;
        Ok(())
    }

    pub fn analysis(&self, id: i64) -> Result<Option<Analysis>> {
        let data: Option<String> = self
            .conn
            .query_row("SELECT data FROM analysis WHERE file_id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(data.and_then(|d| serde_json::from_str(&d).ok()))
    }

    pub fn waveform(&self, id: i64) -> Result<Option<Vec<(f32, f32)>>> {
        let blob: Option<Option<Vec<u8>>> = self
            .conn
            .query_row("SELECT peaks FROM analysis WHERE file_id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(blob.flatten().map(|b| blob_to_peaks(&b)))
    }

    // ---- embeddings -------------------------------------------------------

    pub fn pending_embeddings(&self, model: &str, limit: usize) -> Result<Vec<(i64, PathBuf)>> {
        self.pending(
            "SELECT f.id, r.path, f.rel_path FROM files f JOIN roots r ON r.id = f.root_id
             LEFT JOIN embeddings e ON e.file_id = f.id
             WHERE f.missing = 0 AND r.online = 1 AND (e.file_id IS NULL OR e.model <> ?1)
             ORDER BY f.id LIMIT ?2",
            params![model, limit as i64],
        )
    }

    pub fn save_embedding(&self, id: i64, model: &str, v: &[f32]) -> Result<()> {
        self.conn.execute(
            "INSERT INTO embeddings (file_id, model, vector) VALUES (?1, ?2, ?3)
             ON CONFLICT(file_id) DO UPDATE SET model = ?2, vector = ?3",
            params![id, model, vector_to_blob(v)],
        )?;
        Ok(())
    }

    /// Every stored vector of `model` for visible samples: the ids and one
    /// flat array, `dim` floats per id.
    pub fn embeddings(&self, model: &str, dim: usize) -> Result<(Vec<i64>, Vec<f32>)> {
        let mut ids = Vec::new();
        let mut flat = Vec::new();
        self.each_embedding(model, dim, |id, v| {
            ids.push(id);
            flat.extend_from_slice(v);
        })?;
        Ok((ids, flat))
    }

    /// Calls `f` with every stored vector of `model` for visible samples, one
    /// at a time, so a big library's vectors needn't all be in memory.
    pub fn each_embedding(
        &self,
        model: &str,
        dim: usize,
        mut f: impl FnMut(i64, &[f32]),
    ) -> Result<()> {
        let mut st = self.conn.prepare(
            "SELECT e.file_id, e.vector FROM embeddings e JOIN files f ON f.id = e.file_id
             JOIN roots r ON r.id = f.root_id
             WHERE e.model = ?1 AND f.missing = 0 AND r.online = 1 ORDER BY e.file_id",
        )?;
        let mut rows = st.query([model])?;
        while let Some(r) = rows.next()? {
            let blob = r.get_ref(1)?.as_blob()?;
            if let Some(v) = blob_to_vector(blob, dim) {
                f(r.get(0)?, &v);
            }
        }
        Ok(())
    }

    /// The library's vectors of `model` as a similarity index, read in two
    /// passes (the average first) so only the small index is ever whole in
    /// memory.
    pub fn vector_index(&self, model: &str, dim: usize) -> Result<crate::similar::VectorIndex> {
        let mut mean = crate::similar::MeanBuilder::new(dim);
        self.each_embedding(model, dim, |_, v| mean.add(v))?;
        let mut index = crate::similar::VectorIndex::with_mean(dim, &mean);
        self.each_embedding(model, dim, |id, v| index.insert(id, v))?;
        Ok(index)
    }

    // ---- labels -----------------------------------------------------------

    /// Sets instrument or genre from a source with a confidence (for the
    /// classifier), respecting stronger sources.
    pub fn set_label(
        &self,
        id: i64,
        field: &str,
        value: Option<&str>,
        src: Source,
        conf: Option<f32>,
    ) -> Result<()> {
        let (col, src_col, conf_col) = match field {
            "instrument" => ("instrument", "instrument_src", "instrument_conf"),
            "genre" => ("genre", "genre_src", "genre_conf"),
            _ => anyhow::bail!("unknown label {field}"),
        };
        let sql = format!(
            "UPDATE files SET {col} = ?2, {src_col} = ?3, {conf_col} = ?4 WHERE id = ?1
             AND (CASE {src_col} WHEN 'dsp' THEN 0 WHEN 'ai' THEN 1 WHEN 'name' THEN 2 WHEN 'user' THEN 3 ELSE -1 END) <= ?5"
        );
        let src_s = value.map(|_| src.as_str());
        self.conn.execute(
            &sql,
            params![id, value, src_s, conf.map(f64::from), src as i64],
        )?;
        if field == "instrument" && value.is_some_and(crate::tags::is_drum) {
            // A key measured before we knew it was a drum is noise.
            self.conn.execute(
                "UPDATE files SET key_tonic = NULL, key_minor = NULL, key_src = NULL
                 WHERE id = ?1 AND key_src = 'dsp'",
                [id],
            )?;
        }
        index_search(&self.conn, id)?;
        Ok(())
    }

    /// A correction from the user. `None` clears it, so the next best
    /// source shows again after the next rescan or classification.
    pub fn set_user_instrument(&self, id: i64, value: Option<&str>) -> Result<()> {
        if value.is_none() {
            self.conn.execute(
                "UPDATE files SET instrument = NULL, instrument_src = NULL, instrument_conf = NULL
                 WHERE id = ?1 AND instrument_src = 'user'",
                [id],
            )?;
            self.reapply_name_tags(id)?;
            return Ok(());
        }
        self.set_label(id, "instrument", value, Source::User, None)
    }

    pub fn set_user_genre(&self, id: i64, value: Option<&str>) -> Result<()> {
        if value.is_none() {
            self.conn.execute(
                "UPDATE files SET genre = NULL, genre_src = NULL, genre_conf = NULL
                 WHERE id = ?1 AND genre_src = 'user'",
                [id],
            )?;
            self.reapply_name_tags(id)?;
            return Ok(());
        }
        self.set_label(id, "genre", value, Source::User, None)
    }

    pub fn set_user_kind(&self, id: i64, kind: Kind) -> Result<()> {
        set_kind(&self.conn, id, Some(kind), Source::User)?;
        index_search(&self.conn, id)
    }

    pub fn set_user_bpm(&self, id: i64, bpm: Option<f32>) -> Result<()> {
        set_bpm(&self.conn, id, bpm, Source::User)
    }

    pub fn set_user_key(&self, id: i64, key: Option<(u8, bool)>) -> Result<()> {
        set_key(&self.conn, id, key, Source::User)
    }

    fn reapply_name_tags(&self, id: i64) -> Result<()> {
        let (rel, root): (String, String) = self.conn.query_row(
            "SELECT f.rel_path, r.name FROM files f JOIN roots r ON r.id = f.root_id WHERE f.id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        apply_name_tags(&self.conn, id, &tags::from_path(Path::new(&rel), &root))?;
        index_search(&self.conn, id)
    }

    /// Samples whose instrument (or genre) the user or the name settled:
    /// what the classifier learns from. Returns (id, label).
    pub fn trusted_labels(&self, field: &str) -> Result<Vec<(i64, String)>> {
        let (col, src) = match field {
            "instrument" => ("instrument", "instrument_src"),
            "genre" => ("genre", "genre_src"),
            _ => anyhow::bail!("unknown label {field}"),
        };
        let sql = format!(
            "SELECT id, {col} FROM files WHERE missing = 0 AND {col} IS NOT NULL AND {src} IN ('name', 'user')"
        );
        let mut st = self.conn.prepare(&sql)?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Samples whose instrument (or genre) nothing better than a guess has
    /// set: what the classifier labels.
    pub fn label_targets(&self, field: &str) -> Result<Vec<i64>> {
        let src = match field {
            "instrument" => "instrument_src",
            "genre" => "genre_src",
            _ => anyhow::bail!("unknown label {field}"),
        };
        let sql = format!(
            "SELECT id FROM files WHERE missing = 0 AND ({src} IS NULL OR {src} IN ('ai', 'dsp'))"
        );
        let mut st = self.conn.prepare(&sql)?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---- favorites and collections ----------------------------------------

    pub fn set_favorite(&self, id: i64, on: bool) -> Result<()> {
        if on {
            self.conn.execute(
                "INSERT OR IGNORE INTO favorites (file_id) VALUES (?1)",
                [id],
            )?;
        } else {
            self.conn
                .execute("DELETE FROM favorites WHERE file_id = ?1", [id])?;
        }
        Ok(())
    }

    pub fn collections(&self) -> Result<Vec<Collection>> {
        let mut st = self.conn.prepare(
            "SELECT c.id, c.name, (SELECT count(*) FROM collection_items i WHERE i.collection_id = c.id)
             FROM collections c ORDER BY c.name COLLATE NOCASE",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Collection {
                id: r.get(0)?,
                name: r.get(1)?,
                files: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn create_collection(&self, name: &str) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO collections (name) VALUES (?1) ON CONFLICT(name) DO NOTHING",
            [name],
        )?;
        Ok(self
            .conn
            .query_row("SELECT id FROM collections WHERE name = ?1", [name], |r| {
                r.get(0)
            })?)
    }

    pub fn rename_collection(&self, id: i64, name: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE collections SET name = ?2 WHERE id = ?1",
            params![id, name],
        )?;
        Ok(())
    }

    pub fn delete_collection(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM collections WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn add_to_collection(&self, collection: i64, file: i64) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO collection_items (collection_id, file_id) VALUES (?1, ?2)",
            [collection, file],
        )?;
        Ok(())
    }

    pub fn remove_from_collection(&self, collection: i64, file: i64) -> Result<()> {
        self.conn.execute(
            "DELETE FROM collection_items WHERE collection_id = ?1 AND file_id = ?2",
            [collection, file],
        )?;
        Ok(())
    }

    /// The collections a sample is in.
    pub fn collections_of(&self, file: i64) -> Result<Vec<i64>> {
        let mut st = self
            .conn
            .prepare("SELECT collection_id FROM collection_items WHERE file_id = ?1")?;
        let rows = st.query_map([file], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---- duplicates -------------------------------------------------------

    /// Groups of samples with matching full SHA-256 digests, largest groups first.
    ///
    /// The cheap scan fingerprint only shortlists candidates; it is never proof
    /// of a duplicate. Reuse a full digest only for the current on-disk version.
    pub fn exact_duplicates(&self) -> Result<Vec<Vec<i64>>> {
        self.exact_duplicates_with(sample_digest)
    }

    fn exact_duplicates_with(
        &self,
        digest: impl Fn(&Path, u64, &str) -> io::Result<[u8; 32]>,
    ) -> Result<Vec<Vec<i64>>> {
        let mut st = self.conn.prepare(
            "WITH candidates AS (
                 SELECT f.size, f.fingerprint
                 FROM files f JOIN roots r ON r.id = f.root_id
                 WHERE f.missing = 0 AND r.online = 1 AND f.fingerprint <> ''
                 GROUP BY f.size, f.fingerprint HAVING count(*) > 1
             )
             SELECT f.id, r.path, f.rel_path, f.size, f.mtime, f.fingerprint, d.stamp, d.sha256
             FROM candidates c JOIN files f ON f.size = c.size AND f.fingerprint = c.fingerprint
             JOIN roots r ON r.id = f.root_id
             LEFT JOIN duplicate_digests d ON d.file_id = f.id
             WHERE f.missing = 0 AND r.online = 1
             ORDER BY f.id",
        )?;
        let mut rows = st.query([])?;
        let mut groups = std::collections::HashMap::<[u8; 32], Vec<i64>>::new();
        let mut refreshes = Vec::new();
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let root: String = row.get(1)?;
            let relative: String = row.get(2)?;
            let scanned_size: i64 = row.get(3)?;
            let Ok(size) = u64::try_from(scanned_size) else {
                continue;
            };
            let path = Path::new(&root).join(&relative);
            let Ok(stamp) = sample_path_stamp(&path, size) else {
                continue;
            };
            let cached_stamp: Option<String> = row.get(6)?;
            let cached_digest = if cached_stamp.as_deref() == Some(stamp.as_str()) {
                let data: Option<Vec<u8>> = row.get(7)?;
                data.and_then(|bytes| <[u8; 32]>::try_from(bytes).ok())
            } else {
                None
            };
            let hash = if let Some(hash) = cached_digest {
                hash
            } else {
                let Ok(hash) = digest(&path, size, &stamp) else {
                    continue;
                };
                let mtime: i64 = row.get(4)?;
                let fingerprint: String = row.get(5)?;
                refreshes.push((
                    id,
                    root,
                    relative,
                    scanned_size,
                    mtime,
                    fingerprint,
                    stamp,
                    hash,
                ));
                hash
            };
            groups.entry(hash).or_default().push(id);
        }
        drop(rows);
        drop(st);

        if !refreshes.is_empty() {
            // Never keep a write lock while opening or hashing audio. Recheck
            // the scanned row in case a background scan updated it meanwhile.
            let tx = self.conn.unchecked_transaction()?;
            {
                let mut save = tx.prepare(
                    "INSERT INTO duplicate_digests (file_id, stamp, sha256)
                     SELECT f.id, ?7, ?8 FROM files f JOIN roots r ON r.id = f.root_id
                     WHERE f.id = ?1 AND r.path = ?2 AND f.rel_path = ?3
                       AND f.size = ?4 AND f.mtime = ?5 AND f.fingerprint = ?6
                       AND f.missing = 0 AND r.online = 1
                     ON CONFLICT(file_id) DO UPDATE SET stamp = excluded.stamp, sha256 = excluded.sha256",
                )?;
                for (id, root, relative, size, mtime, fingerprint, stamp, hash) in refreshes {
                    save.execute(params![
                        id,
                        root,
                        relative,
                        size,
                        mtime,
                        fingerprint,
                        stamp,
                        &hash[..]
                    ])?;
                }
            }
            tx.commit()?;
        }
        let mut out: Vec<_> = groups.into_values().filter(|ids| ids.len() > 1).collect();
        out.sort_unstable_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        Ok(out)
    }

    // ---- settings ---------------------------------------------------------

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
            [key, value],
        )?;
        Ok(())
    }
}

/// The key that shares its notes: A minor and C major, for example.
pub fn relative_key(tonic: u8, minor: bool) -> (u8, bool) {
    if minor {
        ((tonic + 3) % 12, false)
    } else {
        ((tonic + 9) % 12, true)
    }
}

/// Cheap file version for cache validation; full precision is independent of
/// the scanner's stored timestamp. Unix change time also catches replacements
/// and writes followed by restoring the old modification time.
fn sample_stamp(meta: &Metadata, size: u64) -> io::Result<String> {
    if !meta.is_file() || meta.len() != size {
        return Err(io::Error::other(
            "sample changed size or is not a regular file",
        ));
    }
    let mut stamp = format!("{size}:{:?}", meta.modified()?);
    #[cfg(unix)]
    {
        use std::fmt::Write as _;
        use std::os::unix::fs::MetadataExt;
        let _ = write!(
            stamp,
            ":{}:{}:{}:{}",
            meta.dev(),
            meta.ino(),
            meta.ctime(),
            meta.ctime_nsec()
        );
    }
    #[cfg(windows)]
    {
        // Stable std exposes creation and last-write times, not the NT file
        // identifier/change time. A rewrite preserving both times and size
        // is indistinguishable unless the scanner detects a changed row.
        use std::fmt::Write as _;
        use std::os::windows::fs::MetadataExt;
        let _ = write!(stamp, ":{}", meta.creation_time());
    }
    Ok(stamp)
}

fn sample_path_stamp(path: &Path, size: u64) -> io::Result<String> {
    // Like scanning, compare the regular target of an intentional file link.
    sample_stamp(&fs::metadata(path)?, size)
}

fn sample_digest(path: &Path, mut size: u64, stamp: &str) -> io::Result<[u8; 32]> {
    let total_size = size;
    let mut file = File::open(path)?;
    if sample_stamp(&file.metadata()?, total_size)? != stamp {
        return Err(io::Error::other("sample changed while opening it"));
    }
    let mut hash = Sha256::new();
    let mut buf = [0; 64 * 1024];
    while size > 0 {
        let len = size.min(buf.len() as u64) as usize;
        file.read_exact(&mut buf[..len])?;
        hash.update(&buf[..len]);
        size -= len as u64;
    }
    if sample_stamp(&file.metadata()?, total_size)? != stamp
        || sample_path_stamp(path, total_size)? != stamp
    {
        return Err(io::Error::other("sample changed while reading it"));
    }
    Ok(hash.finalize().into())
}

/// Points a hidden sample at the file it moved to, keeping its favorites,
/// collections and analysis. The old name's tags no longer apply; the new
/// name's do.
fn move_file(
    conn: &Connection,
    id: i64,
    root: i64,
    root_name: &str,
    rel_path: &str,
    mtime: i64,
) -> Result<()> {
    let (name, folder, ext) = split_rel(rel_path);
    let tags = tags::from_path(Path::new(rel_path), root_name);
    let (pack, pack_dir) = pack_for(conn, root, root_name, &folder)?;
    conn.execute(
        "UPDATE files SET root_id = ?2, rel_path = ?3, name = ?4, folder = ?5, pack = ?6,
             pack_dir = ?7, ext = ?8, mtime = ?9, missing = 0 WHERE id = ?1",
        params![id, root, rel_path, name, folder, pack, pack_dir, ext, mtime],
    )?;
    // Moves are inferred using a partial fingerprint: don't trust the old
    // path's full digest for the new file, even if the scan metadata matches.
    conn.execute("DELETE FROM duplicate_digests WHERE file_id = ?1", [id])?;
    clear_source(conn, id, Source::Name)?;
    apply_name_tags(conn, id, &tags)?;
    index_search(conn, id)?;
    Ok(())
}

/// The pack a file in `folder` goes in until the scan ends and works the
/// packs out: what other files in that folder are in, or else the first
/// folder.
fn pack_for(
    conn: &Connection,
    root: i64,
    root_name: &str,
    folder: &str,
) -> Result<(String, String)> {
    let known: Option<(String, String)> = conn
        .query_row(
            "SELECT pack, pack_dir FROM files WHERE root_id = ?1 AND folder = ?2 LIMIT 1",
            params![root, folder],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some(k) = known {
        return Ok(k);
    }
    let first = folder.split('/').next().unwrap_or("").to_string();
    Ok((crate::packs::pack_name(&first, root_name), first))
}

/// Brings an older library up to date with the schema.
fn migrate(conn: &Connection) -> Result<()> {
    let has_pack_dir: bool = conn
        .prepare("SELECT 1 FROM pragma_table_info('files') WHERE name = 'pack_dir'")?
        .exists([])?;
    if !has_pack_dir {
        conn.execute_batch(
            "ALTER TABLE files ADD COLUMN pack_dir TEXT NOT NULL DEFAULT '';
             UPDATE files SET pack_dir = CASE WHEN folder = '' THEN '' ELSE pack END;",
        )?;
    }
    // Older versions called every sample with a tempo in its name a loop,
    // which overruled what the audio said. Hand those back to the audio.
    let name_tags: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'name_tags_version'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    if name_tags.as_deref() != Some("2") {
        let tx = conn.unchecked_transaction()?;
        let rows: Vec<(i64, String)> = {
            let mut st = tx.prepare(
                "SELECT id, rel_path FROM files WHERE kind_src = 'name' AND kind = 'loop'",
            )?;
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?
        };
        for (id, rel) in rows {
            let t = tags::from_path(Path::new(&rel), "");
            if t.kind == Some(Kind::Loop) {
                continue;
            }
            let (kind, src) = match t.kind {
                Some(k) => (Some(k.as_str().to_string()), Some("name")),
                None => {
                    let data: Option<String> = tx
                        .query_row("SELECT data FROM analysis WHERE file_id = ?1", [id], |r| {
                            r.get(0)
                        })
                        .optional()?;
                    let dsp = data
                        .and_then(|d| serde_json::from_str::<Option<Analysis>>(&d).ok())
                        .flatten()
                        .map(|a| if a.is_loop { "loop" } else { "oneshot" });
                    (dsp.map(str::to_string), dsp.map(|_| "dsp"))
                }
            };
            tx.execute(
                "UPDATE files SET kind = ?2, kind_src = ?3 WHERE id = ?1",
                params![id, kind, src],
            )?;
            index_search(&tx, id)?;
        }
        tx.execute(
            "INSERT INTO settings (key, value) VALUES ('name_tags_version', '2')
             ON CONFLICT(key) DO UPDATE SET value = '2'",
            [],
        )?;
        tx.commit()?;
    }
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS files_folder ON files (root_id, folder);
         CREATE INDEX IF NOT EXISTS files_pack ON files (root_id, pack_dir);",
    )?;
    Ok(())
}

/// The hidden sample a new file is a move of, if any: one with the same size
/// and fingerprint. A sample indexed before fingerprints read the middle of
/// the file only has the weaker old one, so it must also have the same
/// file name: a move keeps the name, two stems of a kit don't share it.
fn moved_from(conn: &Connection, fp: &str, size: i64, rel: &str) -> Result<Option<i64>> {
    if fp.is_empty() {
        return Ok(None);
    }
    let old_fp = fp
        .strip_prefix("2:")
        .and_then(|s| s.split_once(':'))
        .map(|(_, o)| o);
    let (name, _, ext) = split_rel(rel);
    Ok(conn
        .query_row(
            "SELECT id FROM files WHERE missing = 1 AND size = ?2 AND (
                 fingerprint = ?1
                 OR (?3 IS NOT NULL AND fingerprint = ?3 AND name = ?4 AND ext = ?5)
             )
             ORDER BY fingerprint = ?1 DESC LIMIT 1",
            params![fp, size, old_fp, name, ext],
            |r| r.get(0),
        )
        .optional()?)
}

fn facet_sql(col: &str, in_pack: bool) -> String {
    let in_pack = if in_pack {
        "AND f.root_id = ?1 AND f.pack_dir = ?2"
    } else {
        ""
    };
    format!(
        "SELECT {col}, count(*) FROM files f JOIN roots r ON r.id = f.root_id
         WHERE f.missing = 0 AND r.online = 1 AND {col} IS NOT NULL {in_pack}
         GROUP BY {col} ORDER BY count(*) DESC, {col}"
    )
}

fn split_rel(rel: &str) -> (String, String, String) {
    let p = Path::new(rel);
    let name = p
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = p
        .extension()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let folder = p
        .parent()
        .map(|f| f.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    (name, folder, ext)
}

fn clear_source(conn: &Connection, id: i64, src: Source) -> Result<()> {
    let s = src.as_str();
    conn.execute(
        "UPDATE files SET
            instrument = CASE WHEN instrument_src = ?2 THEN NULL ELSE instrument END,
            instrument_conf = CASE WHEN instrument_src = ?2 THEN NULL ELSE instrument_conf END,
            instrument_src = CASE WHEN instrument_src = ?2 THEN NULL ELSE instrument_src END,
            kind = CASE WHEN kind_src = ?2 THEN NULL ELSE kind END,
            kind_src = CASE WHEN kind_src = ?2 THEN NULL ELSE kind_src END,
            bpm = CASE WHEN bpm_src = ?2 THEN NULL ELSE bpm END,
            bpm_src = CASE WHEN bpm_src = ?2 THEN NULL ELSE bpm_src END,
            key_tonic = CASE WHEN key_src = ?2 THEN NULL ELSE key_tonic END,
            key_minor = CASE WHEN key_src = ?2 THEN NULL ELSE key_minor END,
            key_src = CASE WHEN key_src = ?2 THEN NULL ELSE key_src END,
            genre = CASE WHEN genre_src = ?2 THEN NULL ELSE genre END,
            genre_conf = CASE WHEN genre_src = ?2 THEN NULL ELSE genre_conf END,
            genre_src = CASE WHEN genre_src = ?2 THEN NULL ELSE genre_src END
         WHERE id = ?1",
        params![id, s],
    )?;
    Ok(())
}

fn current_src(conn: &Connection, id: i64, col: &str) -> Result<Option<String>> {
    Ok(conn.query_row(
        &format!("SELECT {col} FROM files WHERE id = ?1"),
        [id],
        |r| r.get(0),
    )?)
}

fn may_write(conn: &Connection, id: i64, col: &str, src: Source) -> Result<bool> {
    Ok(Source::rank(current_src(conn, id, col)?.as_deref()) <= src as i64)
}

fn set_kind(conn: &Connection, id: i64, kind: Option<Kind>, src: Source) -> Result<()> {
    if may_write(conn, id, "kind_src", src)? {
        conn.execute(
            "UPDATE files SET kind = ?2, kind_src = ?3 WHERE id = ?1",
            params![id, kind.map(Kind::as_str), kind.map(|_| src.as_str())],
        )?;
    }
    Ok(())
}

fn set_bpm(conn: &Connection, id: i64, bpm: Option<f32>, src: Source) -> Result<()> {
    if may_write(conn, id, "bpm_src", src)? {
        conn.execute(
            "UPDATE files SET bpm = ?2, bpm_src = ?3 WHERE id = ?1",
            params![id, bpm.map(f64::from), bpm.map(|_| src.as_str())],
        )?;
    }
    Ok(())
}

fn set_key(conn: &Connection, id: i64, key: Option<(u8, bool)>, src: Source) -> Result<()> {
    if may_write(conn, id, "key_src", src)? {
        conn.execute(
            "UPDATE files SET key_tonic = ?2, key_minor = ?3, key_src = ?4 WHERE id = ?1",
            params![
                id,
                key.map(|k| k.0),
                key.map(|k| k.1),
                key.map(|_| src.as_str())
            ],
        )?;
    }
    Ok(())
}

fn apply_name_tags(conn: &Connection, id: i64, t: &NameTags) -> Result<()> {
    let src = Source::Name;
    if let Some(i) = t.instrument
        && may_write(conn, id, "instrument_src", src)?
    {
        conn.execute(
            "UPDATE files SET instrument = ?2, instrument_src = 'name', instrument_conf = NULL WHERE id = ?1",
            params![id, i],
        )?;
    }
    if let Some(g) = t.genre
        && may_write(conn, id, "genre_src", src)?
    {
        conn.execute(
            "UPDATE files SET genre = ?2, genre_src = 'name', genre_conf = NULL WHERE id = ?1",
            params![id, g],
        )?;
    }
    if t.kind.is_some() {
        set_kind(conn, id, t.kind, src)?;
    }
    if t.bpm.is_some() {
        set_bpm(conn, id, t.bpm, src)?;
    }
    if let Some(k) = t.key {
        set_key(conn, id, Some((k.tonic, k.minor)), src)?;
    }
    Ok(())
}

/// Words that find a sample by what it is, in English, Portuguese and Spanish,
/// so "caixa" finds a file called "snare 01".
fn search_words(instrument: Option<&str>, genre: Option<&str>, kind: Option<&str>) -> String {
    let mut out = String::new();
    for (table, value) in [(tags::INSTRUMENTS, instrument), (tags::GENRES, genre)] {
        if let Some(v) = value {
            out.push_str(&v.replace('_', " "));
            out.push(' ');
            if let Some((_, syn)) = table.iter().find(|(id, _)| *id == v) {
                out.push_str(&syn.join(" "));
                out.push(' ');
            }
        }
    }
    match kind {
        Some("loop") => out.push_str("loop loops"),
        Some("oneshot") => out.push_str("oneshot one shot hit"),
        _ => {}
    }
    out
}

fn index_search(conn: &Connection, id: i64) -> Result<()> {
    let (name, folder, inst, genre, kind): (
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
    ) = conn.query_row(
        "SELECT name, pack || ' ' || folder, instrument, genre, kind FROM files WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;
    let tags = search_words(inst.as_deref(), genre.as_deref(), kind.as_deref());
    // The name is indexed both as typed and split into words, so "darkkick"
    // and "dark kick" both find "DarkKick_01".
    let name_words = format!("{name} {}", tags::words(&name).join(" "));
    let folder_words = format!("{folder} {}", tags::words(&folder).join(" "));
    conn.execute("DELETE FROM search WHERE rowid = ?1", [id])?;
    conn.execute(
        "INSERT INTO search (rowid, name, folder, tags) VALUES (?1, ?2, ?3, ?4)",
        params![id, name_words, folder_words, tags],
    )?;
    Ok(())
}

/// The ORDER BY for a query. Samples with nothing to sort by go last either
/// way, and ties fall back to the name.
fn order_by(q: &Query) -> String {
    let (dir, back) = if q.desc {
        ("DESC", "ASC")
    } else {
        ("ASC", "DESC")
    };
    let name = format!("f.name COLLATE NOCASE {dir}");
    match q.sort {
        Sort::Folder => {
            format!(" ORDER BY f.pack COLLATE NOCASE {dir}, f.folder COLLATE NOCASE {dir}, {name}")
        }
        Sort::Name => format!(" ORDER BY {name}"),
        Sort::Bpm => format!(" ORDER BY f.bpm IS NULL, f.bpm {dir}, {name}"),
        Sort::Key => {
            format!(" ORDER BY f.key_tonic IS NULL, f.key_tonic {dir}, f.key_minor {dir}, {name}")
        }
        Sort::Duration => format!(" ORDER BY a.duration IS NULL, a.duration {dir}, {name}"),
        Sort::Kind => format!(" ORDER BY f.kind IS NULL, f.kind {dir}, {name}"),
        // Newest first unless turned around.
        Sort::Recent => format!(" ORDER BY f.added_at {back}, f.id {back}"),
        // A cheap hash of the id, so the order looks random but stays the same
        // for one seed.
        Sort::Random => format!(
            " ORDER BY ((f.id * 2654435761 + {}) % 4294967291)",
            q.shuffle
        ),
    }
}

/// Turns what the user typed into an FTS5 query: every word must match the
/// start of some word in the name, folder or tags.
fn fts_query(text: &str) -> Option<String> {
    let words = tags::words(text);
    if words.is_empty() {
        return None;
    }
    Some(
        words
            .iter()
            .map(|w| format!("\"{}\"*", w.replace('"', "")))
            .collect::<Vec<_>>()
            .join(" AND "),
    )
}

/// A float as a 16-bit half float, rounded to the nearest. Plenty for an
/// AI vector, at half the space on disk.
fn f32_to_f16(x: f32) -> u16 {
    let b = x.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let exp = ((b >> 23) & 0xff) as i32;
    let man = b & 0x7f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if man != 0 { 0x200 } else { 0 };
    }
    let e = exp - 127 + 15;
    if e >= 0x1f {
        return sign | 0x7c00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let full = man | 0x80_0000;
        let shift = (14 - e) as u32;
        let m = (full + (1 << (shift - 1))) >> shift;
        return sign | m as u16;
    }
    let v = ((e as u32) << 10 | (man >> 13)) + ((man >> 12) & 1);
    sign | v as u16
}

fn f16_to_f32(h: u16) -> f32 {
    let sign = u32::from(h & 0x8000) << 16;
    let exp = u32::from((h >> 10) & 0x1f);
    let man = u32::from(h & 0x3ff);
    match exp {
        0 => {
            let v = man as f32 * (1.0 / 16_777_216.0);
            if sign != 0 { -v } else { v }
        }
        0x1f => f32::from_bits(sign | 0x7f80_0000 | (man << 13)),
        _ => f32::from_bits(sign | ((exp + 112) << 23) | (man << 13)),
    }
}

/// A vector as half floats.
fn vector_to_blob(v: &[f32]) -> Vec<u8> {
    v.iter()
        .flat_map(|f| f32_to_f16(*f).to_le_bytes())
        .collect()
}

/// A stored vector of `dim` numbers, as half floats or, from before 0.1.0
/// was redone, as full floats.
fn blob_to_vector(b: &[u8], dim: usize) -> Option<Vec<f32>> {
    if b.len() == dim * 2 {
        Some(
            b.as_chunks::<2>()
                .0
                .iter()
                .map(|c| f16_to_f32(u16::from_le_bytes(*c)))
                .collect(),
        )
    } else if b.len() == dim * 4 {
        Some(
            b.as_chunks::<4>()
                .0
                .iter()
                .map(|c| f32::from_le_bytes(*c))
                .collect(),
        )
    } else {
        None
    }
}

/// Marks the waveform format with one height per point; the second one
/// says a padding byte follows the last point.
const PEAKS_HEIGHTS: u8 = 1;
const PEAKS_HEIGHTS_PADDED: u8 = 2;

/// A waveform as one byte per point: how far it reaches from the middle,
/// drawn the same up and down. The first byte says the format; an older
/// waveform has two bytes per point (low and high) and an even length.
fn peaks_to_blob(peaks: &[(f32, f32)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(peaks.len() + 2);
    // An odd length tells it apart from the older format.
    let pad = peaks.len() % 2 == 1;
    out.push(if pad {
        PEAKS_HEIGHTS_PADDED
    } else {
        PEAKS_HEIGHTS
    });
    out.extend(peaks.iter().map(|&(lo, hi)| {
        let h = lo.abs().max(hi.abs());
        if h.is_finite() {
            (h.min(1.0) * 255.0).round() as u8
        } else {
            0
        }
    }));
    if pad {
        out.push(0);
    }
    out
}

fn blob_to_peaks(b: &[u8]) -> Vec<(f32, f32)> {
    if b.len() % 2 == 1 && matches!(b.first(), Some(&(PEAKS_HEIGHTS | PEAKS_HEIGHTS_PADDED))) {
        let end = b.len() - usize::from(b[0] == PEAKS_HEIGHTS_PADDED);
        return b[1..end]
            .iter()
            .map(|&h| {
                let h = f32::from(h) / 255.0;
                (-h, h)
            })
            .collect();
    }
    b.as_chunks::<2>()
        .0
        .iter()
        .map(|c| (c[0] as i8 as f32 / 127.0, c[1] as i8 as f32 / 127.0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Key;

    #[test]
    fn duplicates_are_verified_against_current_sample_bytes() {
        let folder = tempfile::tempdir().unwrap();
        let mut lib = Library::in_memory().unwrap();
        let root = lib.add_root(folder.path()).unwrap();
        let files = [
            ("a.wav", [1; 100]),
            ("b.wav", [1; 100]),
            ("c.wav", [2; 100]),
        ];
        for (name, bytes) in files {
            std::fs::write(folder.path().join(name), bytes).unwrap();
        }
        let new: Vec<_> = files.iter().map(|(name, _)| nf(name, "same")).collect();
        lib.apply_scan(root, "samples", &new, &[], &[]).unwrap();
        let rows = lib
            .query(&Query {
                sort: Sort::Name,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(
            lib.exact_duplicates().unwrap(),
            vec![vec![rows[0].id, rows[1].id]]
        );
        std::fs::write(folder.path().join("b.wav"), [3; 101]).unwrap();
        assert!(lib.exact_duplicates().unwrap().is_empty());
    }

    #[test]
    fn duplicate_digests_survive_reopening_and_only_refresh_modified_candidates() {
        let folder = tempfile::tempdir().unwrap();
        let db = folder.path().join("library.sqlite");
        let samples = folder.path().join("samples");
        fs::create_dir(&samples).unwrap();
        for name in ["a.wav", "b.wav", "unique.wav"] {
            fs::write(samples.join(name), [1; 100]).unwrap();
        }
        let mut lib = Library::open(&db).unwrap();
        let root = lib.add_root(&samples).unwrap();
        let new = [
            nf("a.wav", "candidate"),
            nf("b.wav", "candidate"),
            nf("unique.wav", "uncorrelated-fingerprint"),
        ];
        lib.apply_scan(root, "samples", &new, &[], &[]).unwrap();
        let initial = lib
            .exact_duplicates_with(|path, size, stamp| {
                assert_ne!(path.file_name().unwrap(), "unique.wav");
                sample_digest(path, size, stamp)
            })
            .unwrap();
        assert_eq!(initial.iter().map(Vec::len).collect::<Vec<_>>(), [2]);
        drop(lib);

        let mut lib = Library::open(&db).unwrap();
        assert_eq!(
            lib.exact_duplicates_with(|_, _, _| panic!("cached sample was reread"))
                .unwrap(),
            initial
        );

        // Same byte length and deliberately unchanged indexed fingerprint; the
        // actual file stamp, not just its database row, must invalidate reuse.
        let changed = samples.canonicalize().unwrap().join("b.wav");
        let old_time = fs::metadata(&changed).unwrap().modified().unwrap();
        fs::write(&changed, [2; 100]).unwrap();
        File::options()
            .write(true)
            .open(&changed)
            .unwrap()
            .set_modified(old_time - std::time::Duration::from_secs(60))
            .unwrap();
        let reads = std::cell::Cell::new(0);
        assert!(
            lib.exact_duplicates_with(|path, size, stamp| {
                assert_eq!(path, changed);
                reads.set(reads.get() + 1);
                sample_digest(path, size, stamp)
            })
            .unwrap()
            .is_empty()
        );
        assert_eq!(reads.get(), 1);
        assert!(
            lib.exact_duplicates_with(|_, _, _| panic!("refreshed sample was reread"))
                .unwrap()
                .is_empty()
        );

        // A committed scanner update must also drop the digest, even when
        // the filesystem stamp itself hasn't changed since hashing.
        let mut scan_change = nf("b.wav", "candidate");
        scan_change.mtime = 2;
        lib.add_scanned(root, "samples", &[], &[(initial[0][1], scan_change)])
            .unwrap();
        reads.set(0);
        assert!(
            lib.exact_duplicates_with(|path, size, stamp| {
                assert_eq!(path, changed);
                reads.set(reads.get() + 1);
                sample_digest(path, size, stamp)
            })
            .unwrap()
            .is_empty()
        );
        assert_eq!(reads.get(), 1);
    }

    fn nf(rel: &str, fp: &str) -> NewFile {
        NewFile {
            rel_path: rel.into(),
            size: 100,
            mtime: 1,
            fingerprint: fp.into(),
        }
    }

    fn lib_with(files: &[(&str, &str)]) -> (Library, i64) {
        let mut lib = Library::in_memory().unwrap();
        let root = lib.add_root(Path::new("/samples")).unwrap();
        let new: Vec<_> = files.iter().map(|(r, f)| nf(r, f)).collect();
        lib.apply_scan(root, "samples", &new, &[], &[]).unwrap();
        (lib, root)
    }

    fn analysis(is_loop: bool, bpm: Option<f32>) -> Analysis {
        Analysis {
            duration_secs: 1.0,
            is_loop,
            loop_score: if is_loop { 3.0 } else { -3.0 },
            bpm,
            key: Some(Key {
                tonic: 9,
                minor: true,
                confidence: 0.9,
            }),
            root_note: Some(33),
            loudness_lufs: -10.0,
            peak_db: -1.0,
            brightness_hz: 2000.0,
            attack_ms: 5.0,
            tail_ms: 200.0,
        }
    }

    #[test]
    fn scan_tags_and_search() {
        let (lib, _) = lib_with(&[
            ("Trap Kit/Kicks/Hard Kick.wav", "a"),
            ("Trap Kit/Snares/Snr 01.wav", "b"),
            ("Funk BR/Loops/Batida 130 BPM.wav", "c"),
        ]);
        let all = lib.query(&Query::default()).unwrap();
        assert_eq!(all.len(), 3);
        let kicks = lib
            .query(&Query {
                instrument: Some("kick".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(kicks[0].name, "Hard Kick");
        // Portuguese word finds an English-named file through the tags.
        let caixa = lib
            .query(&Query {
                text: "caixa".into(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(caixa.len(), 1);
        assert_eq!(caixa[0].name, "Snr 01");
        let prefix = lib
            .query(&Query {
                text: "har kic".into(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(prefix.len(), 1);
        let funk = lib
            .query(&Query {
                genre: Some("funk_br".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(funk[0].bpm, Some(130.0));
        assert_eq!(funk[0].kind, Some(Kind::Loop));
        assert_eq!(lib.facet("pack").unwrap().len(), 2);
    }

    #[test]
    fn packs_are_the_first_folders() {
        let (lib, root) = lib_with(&[
            ("Trap Pack/Kicks/Kick 1.wav", "a"),
            ("Trap Pack/Loops/Melody 140 BPM.wav", "b"),
            ("Funk/Snare.wav", "c"),
            ("loose.wav", "d"),
        ]);
        let packs = lib.packs().unwrap();
        let names: Vec<&str> = packs.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Funk", "samples", "Trap Pack"]);
        let trap = &packs[2];
        assert_eq!(trap.root_id, root);
        assert_eq!(trap.dir, Path::new("/samples").join("Trap Pack"));
        assert_eq!((trap.files, trap.loops), (2, 1));
        // Files right in the library folder make a pack of their own.
        assert_eq!(packs[1].dir, Path::new("/samples"));
        let in_trap = lib
            .query(&Query {
                root: Some(root),
                pack: Some("Trap Pack".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(in_trap.len(), 2);
        // A pack's filter counts only count its own samples.
        let kinds = lib.facet_in("kind", Some((root, "Trap Pack"))).unwrap();
        let all: i64 = kinds.iter().map(|(_, n)| n).sum();
        assert!(all <= 2, "{kinds:?}");
        let packs_in_trap = lib.facet_in("pack", Some((root, "Trap Pack"))).unwrap();
        assert_eq!(packs_in_trap.len(), 1);
        assert_eq!(lib.facet("pack").unwrap().len(), 3);
    }

    #[test]
    fn the_tempo_in_the_name_weighs_the_length() {
        let (lib, _) = lib_with(&[
            ("Night Drive/Melodies/Dark Pluck 140 Cm.wav", "a"),
            ("Night Drive/Grooves/Groove 140.wav", "b"),
        ]);
        let rows = lib.query(&Query::default()).unwrap();
        // The tempo alone no longer makes either one a loop.
        assert!(rows.iter().all(|r| r.kind.is_none()), "{rows:?}");
        let id = |n: &str| rows.iter().find(|r| r.name == n).unwrap().id;
        let unsure = |duration: f32| Analysis {
            duration_secs: duration,
            loop_score: 0.5,
            is_loop: false,
            ..analysis(false, None)
        };
        // 2.6 s is no whole number of bars at 140: a one shot.
        lib.save_analysis(id("Dark Pluck 140 Cm"), &unsure(2.6), &[])
            .unwrap();
        // Two bars at 140 exactly: a loop.
        lib.save_analysis(id("Groove 140"), &unsure(60.0 / 140.0 * 8.0), &[])
            .unwrap();
        let kind = |n: &str| lib.row(id(n)).unwrap().unwrap().kind;
        assert_eq!(kind("Dark Pluck 140 Cm"), Some(Kind::OneShot));
        assert_eq!(kind("Groove 140"), Some(Kind::Loop));
    }

    #[test]
    fn old_tempo_loops_go_back_to_the_audio() {
        let (lib, _) = lib_with(&[
            ("Pack/Dark Pluck 140 Cm.wav", "a"),
            ("Pack/Loops/Beat 90.wav", "b"),
        ]);
        // What an older version saved.
        lib.conn
            .execute_batch(
                "UPDATE files SET kind = 'loop', kind_src = 'name';
                 DELETE FROM settings WHERE key = 'name_tags_version';",
            )
            .unwrap();
        migrate(&lib.conn).unwrap();
        let rows = lib.query(&Query::default()).unwrap();
        let kind = |n: &str| rows.iter().find(|r| r.name == n).unwrap().kind;
        assert_eq!(kind("Dark Pluck 140 Cm"), None);
        assert_eq!(kind("Beat 90"), Some(Kind::Loop));
    }

    #[test]
    fn sources_keep_their_rank() {
        let (lib, _) = lib_with(&[("Loops/Groove 140 BPM.wav", "a"), ("x/thing.wav", "b")]);
        let rows = lib
            .query(&Query {
                sort: Sort::Name,
                ..Default::default()
            })
            .unwrap();
        let groove = rows
            .iter()
            .find(|r| r.name.starts_with("Groove"))
            .unwrap()
            .id;
        let thing = rows.iter().find(|r| r.name == "thing").unwrap().id;
        // The measured BPM doesn't replace the one in the name.
        lib.save_analysis(groove, &analysis(true, Some(70.0)), &[(-0.5, 0.5)])
            .unwrap();
        assert_eq!(lib.row(groove).unwrap().unwrap().bpm, Some(140.0));
        // But it fills in where the name was silent.
        lib.save_analysis(thing, &analysis(true, Some(92.0)), &[])
            .unwrap();
        let r = lib.row(thing).unwrap().unwrap();
        assert_eq!(
            (r.bpm, r.kind, r.key),
            (Some(92.0), Some(Kind::Loop), Some((9, true)))
        );
        assert!(r.analyzed);
        // The classifier can't override the user.
        lib.set_user_instrument(thing, Some("perc")).unwrap();
        lib.set_label(thing, "instrument", Some("kick"), Source::Ai, Some(0.9))
            .unwrap();
        assert_eq!(
            lib.row(thing).unwrap().unwrap().instrument.as_deref(),
            Some("perc")
        );
        lib.set_user_instrument(thing, None).unwrap();
        lib.set_label(thing, "instrument", Some("kick"), Source::Ai, Some(0.9))
            .unwrap();
        let r = lib.row(thing).unwrap().unwrap();
        assert_eq!(
            (r.instrument.as_deref(), r.instrument_src),
            (Some("kick"), Some(Source::Ai))
        );
        assert_eq!(lib.waveform(groove).unwrap().unwrap().len(), 1);
    }

    #[test]
    fn exact_bpm_also_finds_half_and_double() {
        let (lib, _) = lib_with(&[
            ("Pad 70 BPM.wav", "fp1"),
            ("Groove 140 BPM.wav", "fp2"),
            ("Keys 100 BPM.wav", "fp3"),
        ]);
        let names = |q: Query| -> Vec<String> {
            lib.query(&Query {
                sort: Sort::Bpm,
                ..q
            })
            .unwrap()
            .into_iter()
            .map(|r| r.name)
            .collect()
        };
        let exact = Query {
            bpm_min: Some(139.5),
            bpm_max: Some(140.5),
            ..Query::default()
        };
        assert_eq!(names(exact.clone()), ["Groove 140 BPM"]);
        assert_eq!(
            names(Query {
                bpm_half_double: true,
                ..exact
            }),
            ["Pad 70 BPM", "Groove 140 BPM"]
        );
    }

    #[test]
    fn sorts_both_ways_and_shuffles_the_same_each_time() {
        let (lib, _) = lib_with(&[
            ("b.wav", "fp1"),
            ("a.wav", "fp2"),
            ("d.wav", "fp3"),
            ("c.wav", "fp4"),
        ]);
        let names = |q: Query| -> Vec<String> {
            lib.query(&q).unwrap().into_iter().map(|r| r.name).collect()
        };
        let up = Query {
            sort: Sort::Name,
            ..Query::default()
        };
        assert_eq!(names(up.clone()), ["a", "b", "c", "d"]);
        assert_eq!(names(Query { desc: true, ..up }), ["d", "c", "b", "a"]);
        let shuffled = Query {
            sort: Sort::Random,
            shuffle: 7,
            ..Query::default()
        };
        let first = names(shuffled.clone());
        assert_eq!(first.len(), 4);
        assert_eq!(names(shuffled), first);
    }

    #[test]
    fn moves_keep_favorites_and_analysis() {
        let (mut lib, root) = lib_with(&[("Old/kick.wav", "fp1")]);
        let id = lib.query(&Query::default()).unwrap()[0].id;
        lib.set_favorite(id, true).unwrap();
        lib.save_analysis(id, &analysis(false, None), &[]).unwrap();
        // Renamed on disk: the old path is gone and a new one with the same
        // fingerprint appears.
        lib.apply_scan(
            root,
            "samples",
            &[nf("New/Snare Renamed.wav", "fp1")],
            &[],
            &[],
        )
        .unwrap();
        let rows = lib.query(&Query::default()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, id);
        assert!(rows[0].favorite && rows[0].analyzed);
        assert_eq!(rows[0].instrument.as_deref(), Some("snare"));
        assert_eq!(
            lib.stats().unwrap(),
            Stats {
                files: 1,
                analyzed: 1,
                embedded: 0
            }
        );
    }

    #[test]
    fn missing_files_are_hidden_then_purged() {
        let (mut lib, root) = lib_with(&[("a.wav", "1"), ("b.wav", "2")]);
        let rows = lib
            .query(&Query {
                sort: Sort::Name,
                ..Default::default()
            })
            .unwrap();
        lib.apply_scan(root, "samples", &[], &[], &[rows[0].id])
            .unwrap();
        assert_eq!(lib.query(&Query::default()).unwrap().len(), 1);
        assert_eq!(lib.purge_missing().unwrap(), 1);
    }

    #[test]
    fn half_floats_and_waveforms_round_trip() {
        for x in [
            0.0f32, 1.0, -1.0, 0.5, 0.1234, -0.0421, 1e-5, -3e-7, 65504.0,
        ] {
            let back = f16_to_f32(f32_to_f16(x));
            assert!(
                (back - x).abs() <= x.abs() / 1000.0 + 1e-7,
                "{x} came back {back}"
            );
        }
        let v = [0.25f32, -0.5, 0.0];
        assert_eq!(blob_to_vector(&vector_to_blob(&v), 3).unwrap(), v);
        // Vectors stored as full floats still read.
        let old: Vec<u8> = v.iter().flat_map(|f| f.to_le_bytes()).collect();
        assert_eq!(blob_to_vector(&old, 3).unwrap(), v);
        assert!(blob_to_vector(&old, 5).is_none());

        let peaks = [(-0.5, 0.25), (-0.1, 0.9), (0.0, 0.0)];
        let blob = peaks_to_blob(&peaks);
        assert_eq!(blob.len() % 2, 1);
        let back = blob_to_peaks(&blob);
        assert_eq!(back.len(), 3);
        assert_eq!(blob_to_peaks(&peaks_to_blob(&peaks[..2])).len(), 2);
        assert!((back[0].1 - 0.5).abs() < 0.01 && (back[0].0 + 0.5).abs() < 0.01);
        assert!((back[1].1 - 0.9).abs() < 0.01);
        // The older two bytes per point still read.
        let old = [(-64i8) as u8, 32u8, 0, 127];
        let back = blob_to_peaks(&old);
        assert_eq!(back.len(), 2);
        assert!((back[1].1 - 1.0).abs() < 0.01);
    }

    #[test]
    fn embeddings_collections_duplicates_keys() {
        let (lib, _) = lib_with(&[("a.wav", "same"), ("b.wav", "same"), ("c.wav", "other")]);
        let ids: Vec<i64> = lib
            .query(&Query {
                sort: Sort::Name,
                ..Default::default()
            })
            .unwrap()
            .iter()
            .map(|r| r.id)
            .collect();
        lib.save_embedding(ids[0], "m", &[1.0, 0.0]).unwrap();
        lib.save_embedding(ids[1], "m", &[0.0, 1.0]).unwrap();
        let (eids, flat) = lib.embeddings("m", 2).unwrap();
        assert_eq!(eids, ids[..2]);
        assert_eq!(flat, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(lib.pending_embeddings("m", 10).unwrap().len(), 1);
        let c = lib.create_collection("Beat do Hugo").unwrap();
        lib.add_to_collection(c, ids[2]).unwrap();
        let in_c = lib
            .query(&Query {
                collection: Some(c),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(in_c.len(), 1);
        assert_eq!(lib.collections().unwrap()[0].files, 1);
        assert_eq!(lib.collections_of(ids[2]).unwrap(), vec![c]);
        assert_eq!(lib.label_targets("instrument").unwrap().len(), 3);
        assert_eq!(relative_key(9, true), (0, false));
        assert_eq!(relative_key(0, false), (9, true));
        lib.set_setting("lang", "pt").unwrap();
        assert_eq!(lib.setting("lang").unwrap().as_deref(), Some("pt"));
    }

    #[test]
    fn a_new_analysis_drops_the_old_tempo_and_key() {
        let (lib, _) = lib_with(&[("Misc/Thing.wav", "a")]);
        let id = lib.query(&Query::default()).unwrap()[0].id;
        lib.save_analysis(id, &analysis(true, Some(128.0)), &[])
            .unwrap();
        let row = lib.row(id).unwrap().unwrap();
        assert_eq!(row.bpm, Some(128.0));
        assert!(row.key.is_some());
        // Measured again, now as a one shot with no clear key.
        let mut again = analysis(false, None);
        again.key = None;
        lib.save_analysis(id, &again, &[]).unwrap();
        let row = lib.row(id).unwrap().unwrap();
        assert_eq!(row.kind, Some(Kind::OneShot));
        assert_eq!(row.bpm, None);
        assert_eq!(row.key, None);
    }

    #[test]
    fn a_tempo_from_the_name_survives_a_new_analysis() {
        let (lib, _) = lib_with(&[("Loops/Groove 90 BPM.wav", "a")]);
        let id = lib.query(&Query::default()).unwrap()[0].id;
        lib.save_analysis(id, &analysis(false, None), &[]).unwrap();
        assert_eq!(lib.row(id).unwrap().unwrap().bpm, Some(90.0));
    }

    #[test]
    fn folders_inside_each_other_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let drums = dir.path().join("Drums");
        std::fs::create_dir_all(drums.join("Kicks")).unwrap();
        let lib = Library::in_memory().unwrap();
        lib.add_root(&drums).unwrap();
        let inside = lib.add_root(&drums.join("Kicks")).unwrap_err();
        assert_eq!(
            inside.downcast_ref::<RootOverlap>(),
            Some(&RootOverlap::Inside("Drums".into()))
        );
        let holds = lib.add_root(dir.path()).unwrap_err();
        assert_eq!(
            holds.downcast_ref::<RootOverlap>(),
            Some(&RootOverlap::Holds("Drums".into()))
        );
        // Adding the same folder again is fine, and a sibling too.
        lib.add_root(&drums).unwrap();
        std::fs::create_dir_all(dir.path().join("Drums 2")).unwrap();
        lib.add_root(&dir.path().join("Drums 2")).unwrap();
        assert_eq!(lib.roots().unwrap().len(), 2);
    }

    #[test]
    fn progress_ignores_unplugged_folders() {
        let mut lib = Library::in_memory().unwrap();
        let on = lib.add_root(Path::new("/on")).unwrap();
        let off = lib.add_root(Path::new("/off")).unwrap();
        lib.apply_scan(on, "on", &[nf("a.wav", "a")], &[], &[])
            .unwrap();
        lib.apply_scan(off, "off", &[nf("b.wav", "b"), nf("c.wav", "c")], &[], &[])
            .unwrap();
        for row in lib.query(&Query::default()).unwrap() {
            lib.save_analysis(row.id, &analysis(false, None), &[])
                .unwrap();
        }
        lib.set_root_online(off, false).unwrap();
        let s = lib.stats().unwrap();
        assert_eq!((s.files, s.analyzed), (1, 1));
    }

    #[test]
    fn a_pack_page_reads_through_the_pack_index() {
        let (lib, root) = lib_with(&[("Trap Pack/Kick.wav", "a")]);
        let plan: Vec<String> = lib
            .conn
            .prepare(&format!("EXPLAIN QUERY PLAN {}", facet_sql("f.kind", true)))
            .unwrap()
            .query_map(rusqlite::params![root, "Trap Pack"], |r| {
                r.get::<_, String>(3)
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert!(plan.iter().any(|p| p.contains("files_pack")), "{plan:?}");
        assert_eq!(
            lib.facet_in("instrument", Some((root, "Trap Pack")))
                .unwrap(),
            [("kick".to_string(), 1)]
        );
    }

    #[test]
    fn the_queues_walk_on_from_where_they_stopped() {
        let (lib, _) = lib_with(&[("a.wav", "a"), ("b.wav", "b"), ("c.wav", "c")]);
        let ids: Vec<i64> = lib
            .pending_analysis_after(10, 0)
            .unwrap()
            .iter()
            .map(|p| p.0)
            .collect();
        assert_eq!(ids.len(), 3);
        let next = lib.pending_analysis_after(10, ids[0]).unwrap();
        assert_eq!(next.iter().map(|p| p.0).collect::<Vec<_>>(), ids[1..]);
        lib.save_analysis(ids[1], &analysis(false, None), &[])
            .unwrap();
        let rest = lib.pending_analysis_after(10, ids[0]).unwrap();
        assert_eq!(rest.iter().map(|p| p.0).collect::<Vec<_>>(), [ids[2]]);
        assert!(lib.pending_analysis_after(10, ids[2]).unwrap().is_empty());
        let e = lib.pending_embeddings_after("m", 2, ids[0]).unwrap();
        assert_eq!(e.iter().map(|p| p.0).collect::<Vec<_>>(), ids[1..]);
    }

    /// Done samples before the cursor are not read again: the plan walks the
    /// files table by id from the cursor.
    #[test]
    fn the_queue_reads_from_the_cursor() {
        let (lib, _) = lib_with(&[("a.wav", "a")]);
        let plan: Vec<String> = lib
            .conn
            .prepare(
                "EXPLAIN QUERY PLAN SELECT f.id FROM files f JOIN roots r ON r.id = f.root_id
                 LEFT JOIN analysis a ON a.file_id = f.id
                 WHERE f.id > ?1 AND f.missing = 0 AND r.online = 1
                   AND (a.file_id IS NULL OR a.version < 1) ORDER BY f.id LIMIT 8",
            )
            .unwrap()
            .query_map([0], |r| r.get::<_, String>(3))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert!(
            plan.iter()
                .any(|p| p.contains("INTEGER PRIMARY KEY (rowid>?)")),
            "{plan:?}"
        );
        assert!(!plan.iter().any(|p| p.contains("TEMP B-TREE")), "{plan:?}");
    }
}
