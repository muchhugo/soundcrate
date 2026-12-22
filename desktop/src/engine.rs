//! The work that happens behind the window: scanning folders, watching them
//! for changes, measuring every sound, letting the AI listen to each one and
//! sorting badly named files by what they sound like.
//!
//! Each job runs on its own thread with its own connection to the library and
//! reports back through [`Event`]s, which the window picks up a few times a
//! second. Nothing here blocks the window.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use soundcrate_core::analysis;
use soundcrate_core::audio;
use soundcrate_core::clap::{self, ClapAudio, ClapText};
use soundcrate_core::db::{Library, Source};
use soundcrate_core::scan::{self, ScanProgress, ScanReport};
use soundcrate_core::similar::{self, ClassifyOptions};

use crate::i18n;

/// Names the vectors in the library, so a different model later redoes them.
pub const MODEL_ID: &str = "larger_clap_music-v1";
/// How many points the waveform drawing keeps.
pub const WAVEFORM_POINTS: usize = 600;

/// Where Soundcrate keeps its library and, by default, the AI model.
pub fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("SOUNDCRATE_DATA") {
        return PathBuf::from(dir);
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Soundcrate")
}

pub fn library_path() -> PathBuf {
    data_dir().join("library.db")
}

/// The folder the AI model files are read from: the one chosen in Settings,
/// else `models` in the data folder.
pub fn models_dir(lib: &Library) -> PathBuf {
    lib.setting("models_dir")
        .ok()
        .flatten()
        .map(PathBuf::from)
        .unwrap_or_else(|| data_dir().join("models"))
}

fn uses_default_models_dir(lib: &Library) -> bool {
    lib.setting("models_dir").ok().flatten().is_none()
}

#[derive(Debug, Clone, PartialEq)]
pub enum ModelState {
    Missing,
    /// Bytes done and bytes in total.
    Downloading(u64, u64),
    /// Stopped by the person at bytes done of the total. What arrived
    /// stays, and Continue goes on from there.
    DownloadStopped(u64, u64),
    DownloadFailed(String),
    Loading,
    Ready,
    Failed(String),
}

/// The text model (phrase search and labels) comes after the sound model,
/// so finding similar sounds works while it downloads.
#[derive(Debug, Clone, PartialEq)]
pub enum TextModel {
    Downloading(u64, u64),
    Stopped(u64, u64),
    Failed(String),
    Ready,
}

#[derive(Debug)]
pub enum Event {
    Scanning {
        root: i64,
        progress: ScanProgress,
    },
    Scanned {
        root: i64,
        report: ScanReport,
    },
    /// Tags, analysis or labels changed: the list should be read again.
    LibraryChanged,
    /// New vectors for the similarity index.
    Embedded(Vec<(i64, Vec<f32>)>),
    Model(ModelState),
    TextModel(TextModel),
    /// The vector of a phrase typed in "search by sound".
    TextVector {
        query: String,
        result: Result<Vec<f32>, String>,
    },
    /// The vector of an audio file dropped on the window.
    FileVector {
        path: PathBuf,
        result: Result<Vec<f32>, String>,
    },
    Classified {
        labelled: usize,
    },
    /// A sample the window asked about was heard now, out of turn.
    Heard {
        id: i64,
        result: Result<Vec<f32>, String>,
    },
    Error(String),
}

enum LibCmd {
    Scan(i64),
    ScanAll,
    Changed(PathBuf),
}

enum AiCmd {
    Text(String),
    File(PathBuf),
    Sample(i64, PathBuf),
    ReloadModel,
    Classify,
}

/// How hard the background work may push the computer.
#[derive(Debug, Default)]
pub struct Pace {
    /// The user paused it.
    paused: AtomicBool,
    /// "Fast": analysis uses most of the processor instead of part of it.
    fast: AtomicBool,
    /// Wait while the computer runs on its battery.
    battery_pause: AtomicBool,
    on_battery: AtomicBool,
    /// The person stopped the model download.
    download_stop: AtomicBool,
    /// The text model is downloading in its own thread.
    text_downloading: AtomicBool,
}

impl Pace {
    /// The work should wait for now.
    pub fn holding(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
            || (self.battery_pause.load(Ordering::Relaxed)
                && self.on_battery.load(Ordering::Relaxed))
    }

    /// Files measured at the same time.
    fn workers(&self) -> usize {
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        if self.fast.load(Ordering::Relaxed) {
            cores.saturating_sub(1).clamp(1, 6)
        } else {
            (cores / 2).clamp(1, 3)
        }
    }
}

pub struct Engine {
    lib_tx: Sender<LibCmd>,
    ai_tx: Sender<AiCmd>,
    events: Receiver<Event>,
    pace: Arc<Pace>,
    wake_analysis: Sender<()>,
    wake_ai: Sender<()>,
}

impl Engine {
    pub fn start(db: PathBuf, fast: bool, battery_pause: bool) -> anyhow::Result<Self> {
        // Make sure the file and tables exist before the threads open it.
        Library::open(&db)?;
        let (ev_tx, events) = channel();
        let paused = Arc::new(Pace {
            fast: AtomicBool::new(fast),
            battery_pause: AtomicBool::new(battery_pause),
            ..Default::default()
        });
        {
            let pace = paused.clone();
            std::thread::Builder::new()
                .name("power".into())
                .spawn(move || {
                    loop {
                        pace.on_battery
                            .store(crate::power::on_battery(), Ordering::Relaxed);
                        std::thread::sleep(Duration::from_secs(30));
                    }
                })?;
        }
        let (wa_tx, wa_rx) = channel();
        let (wi_tx, wi_rx) = channel();
        let (lib_tx, lib_rx) = channel();
        let (ai_tx, ai_rx) = channel();

        {
            let (db, ev, wa, wi, own) = (
                db.clone(),
                ev_tx.clone(),
                wa_tx.clone(),
                wi_tx.clone(),
                lib_tx.clone(),
            );
            std::thread::Builder::new()
                .name("library".into())
                .spawn(move || library_thread(db, lib_rx, own, ev, wa, wi))?;
        }
        {
            let (db, ev, p, wi) = (db.clone(), ev_tx.clone(), paused.clone(), wi_tx.clone());
            std::thread::Builder::new()
                .name("analysis".into())
                .spawn(move || analysis_thread(db, wa_rx, ev, p, wi))?;
        }
        {
            let (db, ev, p) = (db.clone(), ev_tx, paused.clone());
            std::thread::Builder::new()
                .name("ai".into())
                .spawn(move || ai_thread(db, ai_rx, wi_rx, ev, p))?;
        }
        let engine = Self {
            lib_tx,
            ai_tx,
            events,
            pace: paused,
            wake_analysis: wa_tx,
            wake_ai: wi_tx,
        };
        engine.scan_all();
        Ok(engine)
    }

    pub fn scan(&self, root: i64) {
        let _ = self.lib_tx.send(LibCmd::Scan(root));
    }

    pub fn scan_all(&self) {
        let _ = self.lib_tx.send(LibCmd::ScanAll);
    }

    pub fn embed_text(&self, text: String) {
        let _ = self.ai_tx.send(AiCmd::Text(text));
        let _ = self.wake_ai.send(());
    }

    pub fn embed_file(&self, path: PathBuf) {
        let _ = self.ai_tx.send(AiCmd::File(path));
        let _ = self.wake_ai.send(());
    }

    /// Hears one sample of the library now, ahead of the queue, and keeps
    /// its vector.
    pub fn embed_sample(&self, id: i64, path: PathBuf) {
        let _ = self.ai_tx.send(AiCmd::Sample(id, path));
        let _ = self.wake_ai.send(());
    }

    /// Stops the model download. What arrived is kept for later.
    pub fn stop_download(&self) {
        self.pace.download_stop.store(true, Ordering::Relaxed);
    }

    pub fn reload_model(&self) {
        self.pace.download_stop.store(false, Ordering::Relaxed);
        let _ = self.ai_tx.send(AiCmd::ReloadModel);
        let _ = self.wake_ai.send(());
    }

    /// Runs the classifier again, after the user corrected a label.
    pub fn classify(&self) {
        let _ = self.ai_tx.send(AiCmd::Classify);
        let _ = self.wake_ai.send(());
    }

    pub fn set_paused(&self, paused: bool) {
        self.pace.paused.store(paused, Ordering::Relaxed);
        if !paused {
            let _ = self.wake_analysis.send(());
            let _ = self.wake_ai.send(());
        }
    }

    pub fn paused(&self) -> bool {
        self.pace.paused.load(Ordering::Relaxed)
    }

    /// Waiting for the charger, with the battery pause on.
    pub fn waiting_for_power(&self) -> bool {
        !self.paused() && self.pace.holding()
    }

    pub fn set_fast(&self, fast: bool) {
        self.pace.fast.store(fast, Ordering::Relaxed);
    }

    pub fn set_battery_pause(&self, on: bool) {
        self.pace.battery_pause.store(on, Ordering::Relaxed);
        let _ = self.wake_analysis.send(());
        let _ = self.wake_ai.send(());
    }

    pub fn try_events(&self) -> impl Iterator<Item = Event> + '_ {
        self.events.try_iter()
    }
}

// ---- scanning and watching -------------------------------------------------

fn library_thread(
    db: PathBuf,
    rx: Receiver<LibCmd>,
    own: Sender<LibCmd>,
    ev: Sender<Event>,
    wake_analysis: Sender<()>,
    wake_ai: Sender<()>,
) {
    let mut lib = match Library::open(&db) {
        Ok(lib) => lib,
        Err(e) => {
            let _ = ev.send(Event::Error(e.to_string()));
            return;
        }
    };
    let mut watcher = make_watcher(own);
    let mut watched: HashSet<PathBuf> = HashSet::new();
    // Changes on disk arrive in bursts; wait for a quiet moment.
    let mut dirty: HashSet<i64> = HashSet::new();
    let mut dirty_since: Option<Instant> = None;

    loop {
        let cmd = match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(c) => Some(c),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let idle = cmd.is_none();
        let roots = lib.roots().unwrap_or_default();
        let mut to_scan: Vec<i64> = Vec::new();
        match cmd {
            Some(LibCmd::Scan(id)) => to_scan.push(id),
            Some(LibCmd::ScanAll) => to_scan.extend(roots.iter().map(|r| r.id)),
            Some(LibCmd::Changed(path)) => {
                if let Some(r) = roots.iter().find(|r| path.starts_with(&r.path)) {
                    dirty.insert(r.id);
                    dirty_since = Some(Instant::now());
                }
            }
            None => {}
        }
        if dirty_since.is_some_and(|t| t.elapsed() > Duration::from_secs(2)) {
            to_scan.extend(dirty.drain());
            dirty_since = None;
        }
        // Folders that come back online (a drive plugged in) get rescanned.
        if idle {
            for r in &roots {
                if !r.online && r.path.is_dir() {
                    to_scan.push(r.id);
                }
            }
        }
        to_scan.sort_unstable();
        to_scan.dedup();
        for id in to_scan {
            let mut last_added = 0;
            let mut progress = |progress: ScanProgress| {
                let _ = ev.send(Event::Scanning { root: id, progress });
                // New samples can be measured while the rest is still found.
                if progress.added > last_added {
                    last_added = progress.added;
                    let _ = wake_analysis.send(());
                }
            };
            match scan::scan_root(&mut lib, id, &mut progress) {
                Ok(report) => {
                    let _ = ev.send(Event::Scanned { root: id, report });
                    if report.added + report.changed + report.moved > 0 {
                        let _ = wake_analysis.send(());
                        let _ = wake_ai.send(());
                    }
                }
                Err(e) => {
                    let _ = ev.send(Event::Error(e.to_string()));
                }
            }
        }
        // Keep watching exactly the folders in the library.
        if let Some(w) = watcher.as_mut() {
            use notify::Watcher;
            let roots = lib.roots().unwrap_or_default();
            let want: HashSet<PathBuf> = roots
                .iter()
                .filter(|r| r.online)
                .map(|r| r.path.clone())
                .collect();
            for p in watched.difference(&want).cloned().collect::<Vec<_>>() {
                let _ = w.unwatch(&p);
                watched.remove(&p);
            }
            for p in want {
                if !watched.contains(&p) && w.watch(&p, notify::RecursiveMode::Recursive).is_ok() {
                    watched.insert(p);
                }
            }
        }
    }
}

/// Files that sit next to samples and never change the library: what DAWs
/// write beside a sample dragged in (Ableton's .asd, REAPER's .reapeaks,
/// Adobe's .pkf), the Mac's hidden files and downloads in progress. A
/// change to one must not rescan a whole library folder.
fn side_file(path: &Path) -> bool {
    const SIDE: &[&str] = &[
        "asd",
        "reapeaks",
        "pkf",
        "peak",
        "gpk",
        "ovw",
        "ini",
        "tmp",
        "part",
        "crdownload",
        "download",
        "log",
    ];
    let hidden = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with('.'));
    let side = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| SIDE.iter().any(|s| s.eq_ignore_ascii_case(e)));
    hidden || side
}

fn make_watcher(tx: Sender<LibCmd>) -> Option<notify::RecommendedWatcher> {
    notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(event) = res {
            use notify::EventKind::*;
            if matches!(event.kind, Create(_) | Modify(_) | Remove(_)) {
                for p in event.paths.into_iter().filter(|p| !side_file(p)) {
                    let _ = tx.send(LibCmd::Changed(p));
                }
            }
        }
    })
    .ok()
}

// ---- analysis ----------------------------------------------------------------

fn wait(wake: &Receiver<()>, d: Duration) -> bool {
    match wake.recv_timeout(d) {
        Ok(()) => {
            // Several wake-ups in a row count as one.
            while wake.try_recv().is_ok() {}
            true
        }
        Err(RecvTimeoutError::Timeout) => true,
        Err(RecvTimeoutError::Disconnected) => false,
    }
}

fn analysis_thread(
    db: PathBuf,
    wake: Receiver<()>,
    ev: Sender<Event>,
    paused: Arc<Pace>,
    wake_ai: Sender<()>,
) {
    let lib = match Library::open(&db) {
        Ok(lib) => lib,
        Err(e) => {
            let _ = ev.send(Event::Error(e.to_string()));
            return;
        }
    };
    let mut last_report = Instant::now();
    // The queue is walked in laps by id. A lap that ends goes back to the
    // start once, for samples that changed behind it.
    let mut after = 0;
    loop {
        let workers = paused.workers();
        if paused.holding() {
            if !wait(&wake, Duration::from_millis(500)) {
                return;
            }
            continue;
        }
        let want = workers * 8;
        let batch = lib.pending_analysis_after(want, after).unwrap_or_default();
        if batch.is_empty() {
            if after > 0 {
                after = 0;
                continue;
            }
            if !wait(&wake, Duration::from_secs(10)) {
                return;
            }
            continue;
        }
        after = batch.last().map_or(0, |b| b.0);
        let results = parallel_map(&batch, workers, |(_, path)| measure(path));
        for ((id, _), r) in batch.iter().zip(results) {
            // A file that makes the decoder panic is marked unreadable, so
            // the next start doesn't stop on it again.
            let r = r.flatten();
            let saved = match r {
                Some((a, peaks)) => lib.save_analysis(*id, &a, &peaks),
                None => lib.save_unreadable(*id),
            };
            if let Err(e) = saved {
                let _ = ev.send(Event::Error(e.to_string()));
            }
        }
        if last_report.elapsed() > Duration::from_millis(1500) {
            let _ = ev.send(Event::LibraryChanged);
            last_report = Instant::now();
        }
        // The end of a lap: tell the window and the AI once nothing is left.
        if batch.len() < want
            && lib
                .pending_analysis_after(1, 0)
                .map(|p| p.is_empty())
                .unwrap_or(false)
        {
            let _ = ev.send(Event::LibraryChanged);
            let _ = wake_ai.send(());
        }
    }
}

/// Measures one file. Long files are cut at five minutes: nobody browses
/// whole songs as samples, and it keeps the queue moving.
fn measure(path: &Path) -> Option<(analysis::Analysis, Vec<(f32, f32)>)> {
    const LONGEST: f64 = 300.0;
    let audio = audio::decode_mono(path, Some(LONGEST)).ok()?;
    if audio.samples.is_empty() {
        return None;
    }
    let mut a = analysis::analyze(&audio);
    // Cut at five minutes: the length shown and used by the player comes
    // from the whole file.
    let read = audio.samples.len() as f64 / f64::from(audio.sample_rate.max(1));
    if read >= LONGEST - 0.01
        && let Some(whole) = audio::header_duration(path)
    {
        a.duration_secs = a.duration_secs.max(whole as f32);
    }
    let peaks = analysis::waveform_peaks(&audio.samples, WAVEFORM_POINTS);
    Some((a, peaks))
}

/// Runs `f` on every item using `workers` threads, keeping the order. An
/// item whose `f` panics gives `None`, and the others go on: one broken file
/// must not stop the analysis of a whole library.
fn parallel_map<T: Sync, R: Send>(
    items: &[T],
    workers: usize,
    f: impl Fn(&T) -> R + Sync,
) -> Vec<Option<R>> {
    let chunk = items.len().div_ceil(workers.max(1)).max(1);
    std::thread::scope(|s| {
        let handles: Vec<_> = items
            .chunks(chunk)
            .map(|c| {
                let f = &f;
                s.spawn(move || {
                    c.iter()
                        .map(|item| {
                            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(item))).ok()
                        })
                        .collect::<Vec<Option<R>>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    })
}

/// The model gave no usable answer for this clip, as opposed to failing to
/// run at all.
fn unhearable(e: &anyhow::Error) -> bool {
    e.to_string().contains("non-finite")
}

// ---- AI: listening, phrase search and labels -----------------------------------

struct Models {
    dir: PathBuf,
    /// The folder is the default one, so the app may download the model there.
    may_download: bool,
    audio: Option<ClapAudio>,
    /// The text model (500 MB) loads for a typed search and is let go after
    /// a while without one.
    text: Option<ClapText>,
    text_used: Instant,
    text_failed: bool,
}

/// How long the text model stays loaded after its last use.
const TEXT_MODEL_KEEP: Duration = Duration::from_secs(120);
/// Clips heard together. One or two keep the model's working memory small
/// for the same speed per clip as bigger batches.
const EMBED_BATCH: usize = 2;

impl Models {
    fn audio_path(&self) -> PathBuf {
        self.dir.join("clap_audio.onnx")
    }
}

fn ai_thread(
    db: PathBuf,
    rx: Receiver<AiCmd>,
    wake: Receiver<()>,
    ev: Sender<Event>,
    paused: Arc<Pace>,
) {
    let lib = match Library::open(&db) {
        Ok(lib) => lib,
        Err(e) => {
            let _ = ev.send(Event::Error(e.to_string()));
            return;
        }
    };
    let mut models = Models {
        dir: models_dir(&lib),
        may_download: uses_default_models_dir(&lib),
        audio: None,
        text: None,
        text_used: Instant::now(),
        text_failed: false,
    };
    load_audio_model(&mut models, &ev, &paused);
    let mut embedded_since_classify = 0usize;
    let mut embed_after = 0i64;
    let mut classify_requested = false;
    let mut last_classify = Instant::now() - Duration::from_secs(3600);

    loop {
        // Requests from the window come first.
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                AiCmd::ReloadModel => {
                    models = Models {
                        dir: models_dir(&lib),
                        may_download: uses_default_models_dir(&lib),
                        audio: None,
                        text: None,
                        text_used: Instant::now(),
                        text_failed: false,
                    };
                    load_audio_model(&mut models, &ev, &paused);
                }
                AiCmd::Text(q) => {
                    let result = embed_text(&mut models, &q);
                    let _ = ev.send(Event::TextVector { query: q, result });
                }
                AiCmd::File(path) => {
                    let result = match models.audio.as_mut() {
                        Some(m) => m.embed_file(&path).map_err(|e| e.to_string()),
                        None => Err("model".into()),
                    };
                    let _ = ev.send(Event::FileVector { path, result });
                }
                AiCmd::Sample(id, path) => {
                    let result = match models.audio.as_mut() {
                        Some(m) => clap::clip_for_file(&path)
                            .map_err(|e| e.to_string())
                            .and_then(|c| m.embed_clips(&[c]).map_err(|e| e.to_string()))
                            .and_then(|mut v| v.pop().ok_or_else(|| "empty".to_string())),
                        None => Err("model".into()),
                    };
                    if let Ok(v) = &result {
                        let _ = lib.save_embedding(id, MODEL_ID, v);
                        let _ = ev.send(Event::Embedded(vec![(id, v.clone())]));
                    }
                    let _ = ev.send(Event::Heard { id, result });
                }
                AiCmd::Classify => classify_requested = true,
            }
        }

        if models.text.is_some() && models.text_used.elapsed() > TEXT_MODEL_KEEP {
            models.text = None;
        }
        let idle = paused.holding() || models.audio.is_none();
        if !idle {
            let mut batch = lib
                .pending_embeddings_after(MODEL_ID, 8, embed_after)
                .unwrap_or_default();
            if batch.is_empty() && embed_after > 0 {
                // The end of a lap: look once more from the start.
                embed_after = 0;
                batch = lib
                    .pending_embeddings_after(MODEL_ID, 8, 0)
                    .unwrap_or_default();
            }
            if let Some((last, _)) = batch.last() {
                embed_after = *last;
            }
            if !batch.is_empty() {
                let clips = parallel_map(&batch, 4, |(_, p)| clap::clip_for_file(p).ok());
                let mut ok_ids = Vec::new();
                let mut ok_clips = Vec::new();
                for ((id, _), c) in batch.iter().zip(clips) {
                    let c = c.flatten();
                    match c {
                        Some(c) => {
                            ok_ids.push(*id);
                            ok_clips.push(c);
                        }
                        // Unreadable: store a zero vector so it isn't retried.
                        None => {
                            let _ = lib.save_embedding(*id, MODEL_ID, &[0.0; clap::DIM]);
                        }
                    }
                }
                let model = models.audio.as_mut().expect("checked above");
                let mut out = Vec::new();
                let mut failed = None;
                for (ids, clips) in ok_ids.chunks(EMBED_BATCH).zip(ok_clips.chunks(EMBED_BATCH)) {
                    match model.embed_clips(clips) {
                        Ok(vecs) => {
                            for (id, v) in ids.iter().zip(vecs) {
                                let _ = lib.save_embedding(*id, MODEL_ID, &v);
                                out.push((*id, v));
                            }
                        }
                        // One bad clip fails its whole batch. Try them one by
                        // one, and keep a zero vector for a clip the model
                        // can't hear, so the queue doesn't stop on it forever.
                        Err(e) if clips.len() > 1 || unhearable(&e) => {
                            for (id, clip) in ids.iter().zip(clips) {
                                match model.embed_clips(std::slice::from_ref(clip)) {
                                    Ok(mut v) => {
                                        if let Some(v) = v.pop() {
                                            let _ = lib.save_embedding(*id, MODEL_ID, &v);
                                            out.push((*id, v));
                                        }
                                    }
                                    Err(e) if unhearable(&e) => {
                                        let _ =
                                            lib.save_embedding(*id, MODEL_ID, &[0.0; clap::DIM]);
                                    }
                                    Err(e) => failed = Some(e),
                                }
                            }
                        }
                        Err(e) => failed = Some(e),
                    }
                }
                if !out.is_empty() {
                    embedded_since_classify += out.len();
                    let _ = ev.send(Event::Embedded(out));
                }
                if let Some(e) = failed {
                    let _ = ev.send(Event::Error(e.to_string()));
                    std::thread::sleep(Duration::from_secs(2));
                }
                // Label as we go on big libraries, not only at the end.
                if embedded_since_classify >= 2000 {
                    classify_requested = true;
                } else {
                    continue;
                }
            } else if embedded_since_classify > 0 {
                classify_requested = true;
            }
        }

        if classify_requested
            && (last_classify.elapsed() > Duration::from_secs(3) || embedded_since_classify == 0)
        {
            classify_requested = false;
            embedded_since_classify = 0;
            last_classify = Instant::now();
            match run_classifier(&lib, &mut models) {
                Ok(labelled) => {
                    let _ = ev.send(Event::Classified { labelled });
                    let _ = ev.send(Event::LibraryChanged);
                }
                Err(e) => {
                    let _ = ev.send(Event::Error(e.to_string()));
                }
            }
            continue;
        }
        if !wait(&wake, Duration::from_secs(10)) {
            return;
        }
    }
}

fn load_audio_model(models: &mut Models, ev: &Sender<Event>, pace: &Arc<Pace>) {
    let path = models.audio_path();
    // Release builds verify cached files and replace missing or mismatched
    // files. A folder explicitly selected in Settings remains user-managed.
    if let Some((url, files)) = crate::download::source().filter(|_| models.may_download) {
        // The sound model first: similar sounds work as soon as it's in.
        let (sound, text): (Vec<_>, Vec<_>) =
            files.into_iter().partition(|f| f.name == "clap_audio.onnx");
        let missing = |files: &[crate::download::ModelFile]| {
            files
                .iter()
                .any(|f| !crate::download::matches_file(&models.dir.join(&f.name), f))
        };
        if missing(&sound) {
            let _ = ev.send(Event::Model(ModelState::Downloading(0, 0)));
            let mut at = (0, 0);
            let result = crate::download::download(
                &url,
                &sound,
                &models.dir,
                &pace.download_stop,
                |done, total| {
                    at = (done, total);
                    let _ = ev.send(Event::Model(ModelState::Downloading(done, total)));
                },
            );
            match result {
                Ok(()) => {}
                Err(e) if e.downcast_ref::<crate::download::Stopped>().is_some() => {
                    let _ = ev.send(Event::Model(ModelState::DownloadStopped(at.0, at.1)));
                    return;
                }
                Err(e) => {
                    let _ = ev.send(Event::Model(ModelState::DownloadFailed(format!("{e:#}"))));
                    return;
                }
            }
        }
        if missing(&text) && !pace.text_downloading.swap(true, Ordering::Relaxed) {
            let (dir, ev, thread_pace) = (models.dir.clone(), ev.clone(), pace.clone());
            let spawned = std::thread::Builder::new()
                .name("text-model".into())
                .spawn(move || {
                    let mut at = (0, 0);
                    let result = crate::download::download(
                        &url,
                        &text,
                        &dir,
                        &thread_pace.download_stop,
                        |d, t| {
                            at = (d, t);
                            let _ = ev.send(Event::TextModel(TextModel::Downloading(d, t)));
                        },
                    );
                    let state = match result {
                        Ok(()) => TextModel::Ready,
                        Err(e) if e.downcast_ref::<crate::download::Stopped>().is_some() => {
                            TextModel::Stopped(at.0, at.1)
                        }
                        Err(e) => TextModel::Failed(format!("{e:#}")),
                    };
                    thread_pace.text_downloading.store(false, Ordering::Relaxed);
                    let _ = ev.send(Event::TextModel(state));
                });
            if spawned.is_err() {
                pace.text_downloading.store(false, Ordering::Relaxed);
            }
        }
    }
    if !path.is_file() {
        let _ = ev.send(Event::Model(ModelState::Missing));
        return;
    }
    let _ = ev.send(Event::Model(ModelState::Loading));
    match ClapAudio::load(&path) {
        Ok(m) => {
            models.audio = Some(m);
            let _ = ev.send(Event::Model(ModelState::Ready));
        }
        Err(e) => {
            let _ = ev.send(Event::Model(ModelState::Failed(e.to_string())));
        }
    }
}

fn embed_text(models: &mut Models, q: &str) -> Result<Vec<f32>, String> {
    models.text_used = Instant::now();
    if models.text.is_none() && !models.text_failed {
        let model = models.dir.join("clap_text.onnx");
        let tok = models.dir.join("tokenizer.json");
        if !model.is_file() || !tok.is_file() {
            return Err("text_missing".into());
        }
        match ClapText::load(&model, &tok) {
            Ok(t) => models.text = Some(t),
            Err(e) => {
                models.text_failed = true;
                return Err(e.to_string());
            }
        }
    }
    let Some(t) = models.text.as_mut() else {
        return Err("text_missing".into());
    };
    let mut v = t.embed(&[q]).map_err(|e| e.to_string())?;
    Ok(v.pop().unwrap_or_default())
}

/// Labels instrument and genre for every sample whose name didn't say, from
/// the samples whose name or user did. Returns how many got a label.
fn run_classifier(lib: &Library, models: &mut Models) -> anyhow::Result<usize> {
    // Read for this run only, and let go when it ends.
    let index = lib.vector_index(MODEL_ID, clap::DIM)?;
    if index.is_empty() {
        return Ok(0);
    }
    let mut labelled = 0;
    for field in ["instrument", "genre"] {
        let known = lib.trusted_labels(field)?;
        let targets = lib.label_targets(field)?;
        if targets.is_empty() {
            continue;
        }
        let mut guesses = similar::classify(&index, &known, &targets, ClassifyOptions::default());
        // With no examples at all, instruments can still be guessed from a
        // description, if the text model is there. Genres can't: a description
        // of a genre says little about a single hit.
        if field == "instrument" && guesses.is_empty() && known.len() < 3 {
            let mut label_vecs = Vec::new();
            for (id, _) in soundcrate_core::tags::INSTRUMENTS {
                if let Ok(v) = embed_text(models, &i18n::describe_instrument(id)) {
                    label_vecs.push((id.to_string(), v));
                }
            }
            if !label_vecs.is_empty() {
                guesses = similar::zero_shot(&index, &label_vecs, &targets)
                    .into_iter()
                    .filter(|g| g.confidence >= 0.5)
                    .collect();
            }
        }
        let got: HashSet<i64> = guesses.iter().map(|g| g.id).collect();
        for g in &guesses {
            lib.set_label(g.id, field, Some(&g.label), Source::Ai, Some(g.confidence))?;
        }
        // Earlier guesses that no longer hold are taken back.
        for id in targets {
            if !got.contains(&id) {
                lib.set_label(id, field, None, Source::Ai, None)?;
            }
        }
        labelled += guesses.len();
    }
    Ok(labelled)
}

#[cfg(test)]
mod worker_tests {
    use super::*;

    #[test]
    fn a_panicking_item_does_not_stop_the_others() {
        let items: Vec<u32> = (0..20).collect();
        let out = parallel_map(&items, 4, |&i| {
            assert!(i != 7, "broken file");
            i * 2
        });
        assert_eq!(out.len(), 20);
        assert_eq!(out[7], None);
        assert_eq!(out[8], Some(16));
        assert_eq!(out.iter().flatten().count(), 19);
    }
}

#[cfg(test)]
mod watch_tests {
    use super::*;

    #[test]
    fn files_beside_samples_do_not_rescan() {
        for p in [
            "Kick.wav.asd",
            ".DS_Store",
            "._Kick.wav",
            "Loop.wav.reapeaks",
            "x.tmp",
        ] {
            assert!(side_file(Path::new(p)), "{p}");
        }
        for p in [
            "Kick.wav",
            "Cover.jpg",
            "Drums Vol.2",
            "New Folder",
            "Loop.AIFF",
        ] {
            assert!(!side_file(Path::new(p)), "{p}");
        }
    }
}
