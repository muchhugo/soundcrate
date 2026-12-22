// No console window behind the app in Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! Soundcrate's window: the sample browser.
//!
//! The library lives in SQLite (see `soundcrate_core::db`). The window keeps
//! the rows it shows, reads them again in the background whenever the search,
//! the filters or the library change, and leaves all slow work to [`engine`].

mod assets;
mod commands;
mod covers;
mod download;
mod drag_out;
mod engine;
mod fonts;
mod i18n;
mod menus;
mod motion;
mod player;
mod power;
mod text_input;
mod theme;
mod view;

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, Bounds, Context, Entity, ExternalPaths, FocusHandle, Focusable, KeyBinding,
    Modifiers, MouseButton, MouseMoveEvent, PathPromptOptions, Pixels, Point, ScrollStrategy,
    SharedString, TitlebarOptions, UniformListScrollHandle, Window, WindowBounds, WindowOptions,
    actions, px, size,
};

use soundcrate_core::audio::{self, PlanarAudio};
use soundcrate_core::db::{Collection, Library, Pack, Query, Root, Row, Sort, Stats};
use soundcrate_core::similar::VectorIndex;
use soundcrate_core::stretch;
use soundcrate_core::tags::Kind;

use engine::{Engine, Event, ModelState, TextModel};
use i18n::{Lang, num, t};
use player::Player;
use text_input::{InputEvent, TextInput};

/// How far the pointer moves with the button down before a click becomes a drag.
const DRAG_START: f32 = 6.0;
/// How long a message shows over the list.
const STATUS_SHOWN: Duration = Duration::from_secs(6);
/// How many results "similar sounds" and "search by sound" show.
/// How far ← and → jump in the sample playing, in seconds.
const SEEK_STEP: f32 = 2.0;
/// How many rows Page Up and Page Down move.
const PAGE_ROWS: usize = 10;
/// How long the search waits after a keystroke before it reads the list.
const SEARCH_PAUSE: Duration = Duration::from_millis(150);
const SIMILAR_RESULTS: usize = 300;

actions!(
    browser,
    [
        Up,
        Down,
        PlayPause,
        ToggleFavorite,
        FindSimilar,
        FocusSearch,
        Escape,
        About,
        OpenSettings,
        CheckUpdates,
        Quit,
        Hide,
        HideOthers,
        ShowAll,
        AddFolder,
        NewCollection,
        RevealSample,
        CopyPath,
        ShowSounds,
        ShowPacks,
        ShowFavorites,
        ThemeSystem,
        ThemeLight,
        ThemeDark,
        LangPt,
        LangEn,
        LangEs,
        VolumeUp,
        VolumeDown,
        SeekBack,
        SeekForward,
        PageUp,
        PageDown,
        First,
        Last
    ]
);

/// How many samples have each instrument, genre and kind.
pub struct Facets {
    pub instruments: Vec<(String, i64)>,
    pub genres: Vec<(String, i64)>,
    pub kinds: Vec<(String, i64)>,
}

/// The filter whose menu is open under its button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterMenu {
    Instrument,
    Genre,
    Key,
    Bpm,
    Kind,
}

/// Which colours the app uses: the computer's choice, or always one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemePref {
    System,
    Light,
    Dark,
}

impl ThemePref {
    pub const ALL: [ThemePref; 3] = [ThemePref::System, ThemePref::Light, ThemePref::Dark];

    fn code(self) -> &'static str {
        match self {
            ThemePref::System => "system",
            ThemePref::Light => "light",
            ThemePref::Dark => "dark",
        }
    }

    fn from_code(code: &str) -> Self {
        match code {
            "light" => ThemePref::Light,
            "dark" => ThemePref::Dark,
            _ => ThemePref::System,
        }
    }
}

/// The page the window shows, picked in the sidebar or by opening a pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    All,
    /// The grid of pack covers.
    Packs,
    /// One pack's samples: its library folder and its folder in it.
    Pack {
        root: i64,
        dir: SharedString,
    },
    Favorites,
    Recent,
    Duplicates,
    Root(i64),
    Collection(i64),
}

/// A part of the settings page, picked in its left column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    General,
    Library,
    Project,
    Model,
    Shortcuts,
    About,
}

impl Section {
    pub const ALL: [Section; 6] = [
        Section::General,
        Section::Library,
        Section::Project,
        Section::Model,
        Section::Shortcuts,
        Section::About,
    ];
}

/// How the list is ranked.
#[derive(Debug, Clone, PartialEq)]
pub enum Mode {
    /// By the sort order, filtered by the search text.
    Normal,
    /// By similarity to a sample in the library.
    Similar { id: i64, name: String },
    /// By similarity to a file dropped on the window.
    File { name: String, vector: Vec<f32> },
    /// By similarity to a phrase.
    Phrase { text: String, vector: Vec<f32> },
}

/// A version of a sample prepared for dragging: in the project's key and
/// tempo, a section, or both.
#[derive(Debug, Clone, PartialEq)]
pub struct Prepared {
    pub id: i64,
    pub path: PathBuf,
}

pub struct Browser {
    pub lang: Lang,
    pub lib: Library,
    pub db_path: PathBuf,
    pub engine: Option<Engine>,
    pub roots: Vec<Root>,
    pub collections: Vec<Collection>,
    pub instruments: Vec<(String, i64)>,
    pub genres: Vec<(String, i64)>,
    pub place: Place,
    /// Pages to go back and forward to.
    pub back: Vec<Place>,
    pub forward: Vec<Place>,
    pub packs: Vec<Pack>,
    /// Each pack's cover thumbnail, once looked for.
    pub covers: HashMap<covers::PackKey, Option<PathBuf>>,
    covers_busy: bool,
    /// Short waveforms for the rows on screen, by sample.
    pub mini_waves: HashMap<i64, Option<Vec<f32>>>,
    mini_waves_busy: bool,
    /// The filter whose menu is open, if any.
    pub filter_menu: Option<FilterMenu>,
    /// The window is narrow, so the rows drop their short waveform.
    pub narrow: bool,
    /// Minor or major, for the next key picked in the filters.
    pub key_minor: bool,
    pub query: Query,
    pub mode: Mode,
    pub rows: Vec<Row>,
    pub scores: HashMap<i64, f32>,
    pub loaded: bool,
    generation: u64,
    preview_generation: u64,
    pub selected: Option<i64>,
    pub playing: Option<i64>,
    /// A press on a row: the sample's id and where it began.
    pub(crate) press: Option<(i64, Point<Pixels>)>,
    /// Samples picked together with Shift or Cmd (Ctrl), to favourite, add
    /// to a collection or drag at once. Empty when only one is selected.
    pub marked: Vec<i64>,
    pub search: Entity<TextInput>,
    pub phrase_mode: bool,
    /// The settings page, open at one of its parts.
    pub settings: Option<Section>,
    pub bpm_input: Entity<TextInput>,
    /// The sort menu under "Sort by" is open.
    pub sort_menu: bool,
    /// The BPM filter takes one tempo instead of a range.
    pub bpm_exact: bool,
    pub bpm_exact_input: Entity<TextInput>,
    pub bpm_from_input: Entity<TextInput>,
    pub bpm_to_input: Entity<TextInput>,
    /// Every instrument shows in the filters, not only the common ones.
    pub all_instruments: bool,
    /// Loops and one shots in the library, for the type tabs.
    pub kinds: Vec<(String, i64)>,
    pub collection_input: Option<Entity<TextInput>>,
    /// The sample whose "more" menu is open, if any.
    pub row_menu: Option<i64>,
    /// The part of that menu that is open: "instrument", "genre" or
    /// "collection".
    pub correcting: Option<&'static str>,
    /// A short message, shown for a few seconds over the bottom of the list.
    pub status: SharedString,
    status_seen: SharedString,
    status_at: Instant,
    pub theme: ThemePref,
    /// Shorter rows in the list.
    pub compact: bool,
    /// Play a sample as soon as it's selected, by a click or the arrows.
    pub autoplay: bool,
    /// Space the app's data and its AI model take on disk, once measured.
    pub disk: Option<(u64, u64)>,
    /// The filter counts of the pack the window shows, which replace the
    /// library's counts there.
    pub pack_facets: Option<Facets>,
    /// The sample in the player, kept when the list moves to a page
    /// without it.
    pub player_row: Option<Row>,
    /// The menu that a click outside it closed last, and when.
    closed_menu: Option<(&'static str, Instant)>,
    pub stats: Stats,
    pub model: ModelState,
    /// The text model's download, once it has started.
    pub text_model: Option<TextModel>,
    pub index: Arc<VectorIndex>,
    pub player: Player,
    pub match_project: bool,
    pub project_bpm: Option<f32>,
    pub project_key: Option<(u8, bool)>,
    pub waveform: Option<(i64, Vec<(f32, f32)>)>,
    pub wave_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Where the volume slider was drawn, for clicks and drags on it.
    pub volume_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    volume_drag: bool,
    /// A press on the empty part of the window's top bar, waiting for the
    /// mouse to move so the window follows it (Mac).
    pub window_drag: bool,
    /// The window fills the screen, so the Mac window buttons are hidden.
    pub fullscreen: bool,
    /// The volume to go back to when sound is turned on again.
    volume_before_mute: f32,
    /// The section picked on the waveform, as fractions of the length.
    pub selection: Option<(f32, f32)>,
    /// The part of the file the player is playing, when it plays a cut.
    played_section: Option<(f32, f32)>,
    selecting: Option<f32>,
    /// A file ready to be dragged out instead of the original.
    pub prepared: Option<Prepared>,
    handle_press: bool,
    pub scroll: UniformListScrollHandle,
    pub packs_scroll: UniformListScrollHandle,
    pub focus: FocusHandle,
    pub scanning: Option<(i64, soundcrate_core::scan::ScanProgress)>,
    last_reload: Instant,
    reload_pending: bool,
    /// Counts keystrokes in the search box, so only the last one searches.
    typing: u64,
    /// Where each sample is in `rows`, by id.
    row_pos: HashMap<i64, usize>,
    /// The sidebar and the counts are read in the background, at most every
    /// so often, since with a big library they take a while.
    sidebar_pending: bool,
    sidebar_busy: bool,
    last_sidebar: Instant,
    stats_busy: bool,
    last_stats: Instant,
    /// Vectors that arrived while the index was being read elsewhere; they
    /// go in once it is free, so the whole index isn't copied for them.
    vector_backlog: Vec<(i64, Vec<f32>)>,
    /// The index is being built from the library in the background; new
    /// vectors wait for it.
    index_loading: bool,
    /// A sample whose similar sounds were asked for before the AI heard it.
    pub hearing: Option<(i64, String)>,
    /// Where to jump once the sample being prepared starts playing.
    seek_after: Option<f32>,
    /// Analysis uses most of the processor ("fast") or part of it.
    pub analysis_fast: bool,
    /// Analysis waits while the computer runs on its battery.
    pub battery_pause: bool,
}

/// What the sidebar shows, read in one go.
struct Sidebar {
    roots: Vec<Root>,
    collections: Vec<Collection>,
    instruments: Vec<(String, i64)>,
    genres: Vec<(String, i64)>,
    kinds: Vec<(String, i64)>,
    packs: Vec<Pack>,
}

impl Browser {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let db_path = engine::library_path();
        let lib = Library::open(&db_path)
            .or_else(|_| Library::in_memory())
            .expect("an in-memory library always opens");
        let lang = lib
            .setting("lang")
            .ok()
            .flatten()
            .and_then(|c| Lang::from_code(&c))
            .unwrap_or_else(Lang::system);
        let project_bpm = lib
            .setting("project_bpm")
            .ok()
            .flatten()
            .and_then(|v| v.parse().ok());
        let project_key = lib.setting("project_key").ok().flatten().and_then(|v| {
            let (t, m) = v.split_once(':')?;
            Some((t.parse().ok()?, m == "1"))
        });
        let match_project = lib.setting("match_project").ok().flatten().as_deref() == Some("1");

        let search = cx.new(|cx| TextInput::new(t(lang, "search"), cx));
        cx.subscribe(&search, |this: &mut Self, _, ev: &InputEvent, cx| {
            this.search_event(ev, cx)
        })
        .detach();
        let bpm_input = cx.new(|cx| TextInput::new("120", cx));
        if let Some(b) = project_bpm {
            bpm_input.update(cx, |i, cx| i.set_text(format!("{b}"), cx));
        }
        cx.subscribe(&bpm_input, |this: &mut Self, _, ev: &InputEvent, cx| {
            if let InputEvent::Changed(text) | InputEvent::Submitted(text) = ev {
                this.set_project_bpm(text.trim().replace(',', ".").parse().ok(), cx);
            }
        })
        .detach();

        FLATS.store(
            lib.setting("flats").ok().flatten().as_deref() == Some("1"),
            Ordering::Relaxed,
        );
        let bpm_exact_input = cx.new(|cx| TextInput::new("140", cx));
        cx.subscribe(
            &bpm_exact_input,
            |this: &mut Self, _, ev: &InputEvent, cx| {
                if let InputEvent::Changed(text) | InputEvent::Submitted(text) = ev {
                    this.set_exact_bpm(parse_bpm(text), cx);
                }
            },
        )
        .detach();
        let bpm_from_input = cx.new(|cx| TextInput::new(t(lang, "from"), cx));
        cx.subscribe(
            &bpm_from_input,
            |this: &mut Self, _, ev: &InputEvent, cx| {
                if let InputEvent::Changed(text) | InputEvent::Submitted(text) = ev {
                    let lo = parse_bpm(text);
                    this.update_query(cx, |q| q.bpm_min = lo);
                }
            },
        )
        .detach();
        let bpm_to_input = cx.new(|cx| TextInput::new(t(lang, "to"), cx));
        cx.subscribe(&bpm_to_input, |this: &mut Self, _, ev: &InputEvent, cx| {
            if let InputEvent::Changed(text) | InputEvent::Submitted(text) = ev {
                let hi = parse_bpm(text);
                this.update_query(cx, |q| q.bpm_max = hi);
            }
        })
        .detach();

        let theme = ThemePref::from_code(&lib.setting("theme").ok().flatten().unwrap_or_default());
        let compact = lib.setting("compact").ok().flatten().as_deref() == Some("1");
        let autoplay = lib.setting("autoplay").ok().flatten().as_deref() != Some("0");
        let analysis_fast = lib.setting("analysis_fast").ok().flatten().as_deref() == Some("1");
        let battery_pause = lib.setting("battery_pause").ok().flatten().as_deref() != Some("0");
        let engine = match Engine::start(db_path.clone(), analysis_fast, battery_pause) {
            Ok(e) => Some(e),
            Err(e) => {
                eprintln!("background work didn't start: {e}");
                None
            }
        };

        let mut this = Self {
            lang,
            lib,
            db_path,
            engine,
            roots: Vec::new(),
            collections: Vec::new(),
            instruments: Vec::new(),
            genres: Vec::new(),
            place: Place::All,
            back: Vec::new(),
            forward: Vec::new(),
            packs: Vec::new(),
            covers: HashMap::new(),
            covers_busy: false,
            mini_waves: HashMap::new(),
            mini_waves_busy: false,
            filter_menu: None,
            narrow: false,
            key_minor: true,
            query: Query::default(),
            mode: Mode::Normal,
            rows: Vec::new(),
            scores: HashMap::new(),
            loaded: false,
            generation: 0,
            preview_generation: 0,
            selected: None,
            playing: None,
            press: None,
            marked: Vec::new(),
            search,
            phrase_mode: false,
            settings: None,
            bpm_input,
            sort_menu: false,
            bpm_exact: false,
            bpm_exact_input,
            bpm_from_input,
            bpm_to_input,
            all_instruments: false,
            kinds: Vec::new(),
            collection_input: None,
            row_menu: None,
            correcting: None,
            status: SharedString::default(),
            status_seen: SharedString::default(),
            status_at: Instant::now(),
            theme,
            compact,
            autoplay,
            disk: None,
            pack_facets: None,
            player_row: None,
            closed_menu: None,
            stats: Stats::default(),
            model: ModelState::Missing,
            text_model: None,
            index: Arc::new(VectorIndex::new(soundcrate_core::clap::DIM, vec![], vec![])),
            player: Player::default(),
            match_project,
            project_bpm,
            project_key,
            waveform: None,
            wave_bounds: Rc::new(Cell::new(None)),
            volume_bounds: Rc::new(Cell::new(None)),
            volume_drag: false,
            window_drag: false,
            fullscreen: false,
            volume_before_mute: 0.8,
            selection: None,
            played_section: None,
            selecting: None,
            prepared: None,
            handle_press: false,
            scroll: UniformListScrollHandle::new(),
            packs_scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            scanning: None,
            last_reload: Instant::now(),
            reload_pending: false,
            typing: 0,
            row_pos: HashMap::new(),
            sidebar_pending: false,
            sidebar_busy: false,
            last_sidebar: Instant::now(),
            stats_busy: false,
            last_stats: Instant::now(),
            vector_backlog: Vec::new(),
            index_loading: false,
            hearing: None,
            seek_after: None,
            analysis_fast,
            battery_pause,
        };
        if let Some(v) = this
            .lib
            .setting("volume")
            .ok()
            .flatten()
            .and_then(|v| v.parse::<f32>().ok())
        {
            this.player.set_volume(v);
        }
        // The folders show at once; packs and counts follow.
        this.roots = this.lib.roots().unwrap_or_default();
        this.refresh_sidebar();
        this.find_covers(cx);
        this.load_index(cx);
        this.reload(cx);
        window.focus(&this.focus, cx);
        menus::set(cx, lang, theme);
        cx.observe_window_appearance(window, |_, _, cx| cx.notify())
            .detach();

        // Pick up what the background threads report, and redraw the
        // playhead, a few times a second.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(60))
                    .await;
                if this.update(cx, |this, cx| this.tick(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        this
    }

    // ---- background events ------------------------------------------------

    fn tick(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        // A message shows for a few seconds, then goes.
        if self.status != self.status_seen {
            self.status_seen = self.status.clone();
            self.status_at = Instant::now();
        } else if !self.status.is_empty() && self.status_at.elapsed() > STATUS_SHOWN {
            self.status = SharedString::default();
            self.status_seen = SharedString::default();
            changed = true;
        }
        let mut reload = false;
        let events: Vec<Event> = self
            .engine
            .as_ref()
            .map(|e| e.try_events().collect())
            .unwrap_or_default();
        for ev in events {
            changed = true;
            match ev {
                Event::Scanning { root, progress } => {
                    // New rows arrived: show them now, not when the walk ends.
                    let grew = self
                        .scanning
                        .is_none_or(|(r, p)| r != root || p.added != progress.added);
                    if grew && progress.added > 0 {
                        self.refresh_sidebar();
                        reload = true;
                    }
                    self.scanning = Some((root, progress));
                }
                Event::Scanned { root, report } => {
                    self.scanning = None;
                    self.refresh_sidebar();
                    // The side bar may not have the folder yet; the list of
                    // folders is short, so read it straight away then.
                    let name = self
                        .roots
                        .iter()
                        .find(|r| r.id == root)
                        .map(|r| r.name.clone())
                        .or_else(|| {
                            let roots = self.lib.roots().ok()?;
                            roots.into_iter().find(|r| r.id == root).map(|r| r.name)
                        })
                        .unwrap_or_default();
                    if report.offline {
                        self.status = format!("{name}: {}", t(self.lang, "offline")).into();
                    } else if report.added + report.moved + report.changed + report.gone > 0 {
                        self.status = format!(
                            "{name}: {} {} {}, {} {}",
                            num(self.lang, report.found as i64),
                            t(self.lang, "samples"),
                            t(self.lang, "found"),
                            num(self.lang, report.added as i64),
                            t(self.lang, "new_files")
                        )
                        .into();
                    }
                    reload = true;
                }
                Event::LibraryChanged | Event::Classified { .. } => {
                    self.refresh_sidebar();
                    reload = true;
                }
                Event::Embedded(vecs) => self.vector_backlog.extend(vecs),
                Event::Model(state) => self.model = state,
                Event::TextModel(state) => self.text_model = Some(state),
                Event::TextVector { query, result } => match result {
                    Ok(vector) => {
                        self.mode = Mode::Phrase {
                            text: query,
                            vector,
                        };
                        self.status = SharedString::default();
                        self.reload(cx);
                    }
                    Err(e) if e == "text_missing" => {
                        self.status = t(self.lang, "text_missing").into()
                    }
                    Err(e) => self.status = e.into(),
                },
                Event::FileVector { path, result } => match result {
                    Ok(vector) => {
                        let name = file_label(&path);
                        self.mode = Mode::File { name, vector };
                        self.status = SharedString::default();
                        self.reload(cx);
                    }
                    Err(_) => self.status = t(self.lang, "need_model").into(),
                },
                Event::Heard { id, result } => {
                    if let Some((wanted, name)) = self.hearing.take() {
                        if wanted != id {
                            self.hearing = Some((wanted, name));
                        } else {
                            match result {
                                Ok(vector) => {
                                    self.status = SharedString::default();
                                    self.show_similar(id, name, vector, cx);
                                }
                                Err(_) => self.status = t(self.lang, "cant_hear").into(),
                            }
                        }
                    }
                }
                Event::Error(e) => self.status = e.into(),
            }
        }
        // A list being ranked holds the index; copying all of it for a few
        // new vectors would stall the window, so they wait their turn.
        if !self.vector_backlog.is_empty()
            && !self.index_loading
            && Arc::strong_count(&self.index) == 1
        {
            let index = Arc::make_mut(&mut self.index);
            for (id, v) in self.vector_backlog.drain(..) {
                index.insert_deferred(id, &v);
            }
            // Once it has doubled, the index is built again from the
            // library in the background, centered on the new average.
            // Doing that here froze the window for a moment on big
            // libraries.
            if index.wants_recenter() {
                self.load_index(cx);
            }
        }
        self.load_sidebar(cx);
        self.load_stats(cx);
        // While the library is being read and analyzed, reading the list
        // again every moment would make it jump and keep the computer busy.
        // A big list waits longer between reads.
        if reload {
            self.reload_pending = true;
            self.find_covers(cx);
        }
        // A short list is cheap to read: new samples show up almost at once.
        let every = if self.rows.len() < 2_000 {
            Duration::from_millis(300)
        } else {
            Duration::from_secs((self.rows.len() as u64 / 20_000).clamp(3, 12))
        };
        if self.reload_pending && self.last_reload.elapsed() > every {
            self.reload(cx);
        }
        if changed || (self.player.is_playing() && !self.player.is_paused()) {
            cx.notify();
        }
    }

    /// Asks for the sidebar to be read again soon, in the background.
    pub fn refresh_sidebar(&mut self) {
        self.sidebar_pending = true;
    }

    fn load_sidebar(&mut self, cx: &mut Context<Self>) {
        // While a scan adds samples, every two seconds is plenty.
        let wait = if self.scanning.is_some() {
            Duration::from_secs(2)
        } else {
            Duration::ZERO
        };
        if !self.sidebar_pending || self.sidebar_busy || self.last_sidebar.elapsed() < wait {
            return;
        }
        self.sidebar_pending = false;
        self.sidebar_busy = true;
        let db = self.db_path.clone();
        let task = cx.background_spawn(async move {
            let lib = Library::open(&db).ok()?;
            Some(Sidebar {
                roots: lib.roots().unwrap_or_default(),
                collections: lib.collections().unwrap_or_default(),
                instruments: lib.facet("instrument").unwrap_or_default(),
                genres: lib.facet("genre").unwrap_or_default(),
                kinds: lib.facet("kind").unwrap_or_default(),
                packs: lib.packs().unwrap_or_default(),
            })
        });
        cx.spawn(async move |this, cx| {
            let sidebar = task.await;
            this.update(cx, |this, cx| {
                this.sidebar_busy = false;
                this.last_sidebar = Instant::now();
                if let Some(s) = sidebar {
                    this.roots = s.roots;
                    this.collections = s.collections;
                    this.instruments = s.instruments;
                    this.genres = s.genres;
                    this.kinds = s.kinds;
                    let old = std::mem::replace(&mut this.packs, s.packs);
                    cx.background_spawn(async move { drop(old) }).detach();
                    this.find_covers(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Reads the counts of samples, analyzed and heard, about once a second.
    fn load_stats(&mut self, cx: &mut Context<Self>) {
        if self.stats_busy || self.last_stats.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.stats_busy = true;
        let db = self.db_path.clone();
        let task = cx.background_spawn(async move { Library::open(&db).ok()?.stats().ok() });
        cx.spawn(async move |this, cx| {
            let stats = task.await;
            this.update(cx, |this, cx| {
                this.stats_busy = false;
                this.last_stats = Instant::now();
                if let Some(s) = stats
                    && s != this.stats
                {
                    this.stats = s;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Looks for the covers of packs that haven't been looked at yet, in the
    /// background.
    fn find_covers(&mut self, cx: &mut Context<Self>) {
        if self.covers_busy {
            return;
        }
        let todo: Vec<Pack> = self
            .packs
            .iter()
            .filter(|p| !self.covers.contains_key(&covers::key(p)))
            .cloned()
            .collect();
        if todo.is_empty() {
            return;
        }
        self.covers_busy = true;
        let task = cx.background_spawn(async move { covers::pack_covers(&todo) });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            this.update(cx, |this, cx| {
                this.covers.extend(found);
                this.covers_busy = false;
                // Packs that showed up meanwhile.
                this.find_covers(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The cover of a pack, by its library folder and its folder in it.
    pub fn cover_of(&self, root: i64, pack_dir: &str) -> Option<&PathBuf> {
        self.covers.get(&(root, pack_dir.to_string()))?.as_ref()
    }

    /// Reads the visible rows without making paint wait for SQLite.
    pub fn load_mini_waves(&mut self, range: std::ops::Range<usize>, cx: &mut Context<Self>) {
        const CACHE_LIMIT: usize = 512;
        const BATCH_LIMIT: usize = 128;
        if self.mini_waves_busy {
            return;
        }
        let Some(rows) = self.rows.get(range.start..range.end.min(self.rows.len())) else {
            return;
        };
        let ids: Vec<i64> = rows
            .iter()
            .map(|row| row.id)
            .filter(|id| !self.mini_waves.contains_key(id))
            .take(BATCH_LIMIT)
            .collect();
        if ids.is_empty() {
            return;
        }
        if self.mini_waves.len() + ids.len() > CACHE_LIMIT {
            self.mini_waves
                .retain(|id, _| rows.iter().take(BATCH_LIMIT).any(|row| row.id == *id));
        }

        self.mini_waves_busy = true;
        let generation = self.generation;
        let db = self.db_path.clone();
        let task = cx.background_spawn(async move {
            let lib = Library::open(&db)?;
            ids.into_iter()
                .map(|id| Ok((id, lib.waveform(id)?.as_deref().map(mini_wave_peaks))))
                .collect::<anyhow::Result<Vec<_>>>()
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.mini_waves_busy = false;
                if this.generation != generation {
                    cx.notify();
                } else if let Ok(waves) = result {
                    this.mini_waves.extend(waves);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn load_index(&mut self, cx: &mut Context<Self>) {
        self.index_loading = true;
        let db = self.db_path.clone();
        let task = cx.background_spawn(async move {
            let lib = Library::open(&db).ok()?;
            lib.vector_index(engine::MODEL_ID, soundcrate_core::clap::DIM)
                .ok()
        });
        cx.spawn(async move |this, cx| {
            let loaded = task.await;
            this.update(cx, |this, cx| {
                this.index_loading = false;
                if let Some(mut index) = loaded {
                    // Vectors that arrived meanwhile are kept.
                    for id in this.index.ids.clone() {
                        if !index.contains(id)
                            && let Some(v) = this.index.vector(id)
                        {
                            index.insert_deferred(id, &v);
                        }
                    }
                    this.index = Arc::new(index);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    // ---- the list ---------------------------------------------------------

    /// Reads the list again in the background, for the current place,
    /// filters, search and mode.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.reload_pending = false;
        self.last_reload = Instant::now();
        self.generation += 1;
        let generation = self.generation;
        let db = self.db_path.clone();
        let mut q = self.query.clone();
        // Waveforms missing last time may be there now.
        self.mini_waves.retain(|_, w| w.is_some());
        let place = self.place.clone();
        match &place {
            Place::Favorites => q.favorites = true,
            Place::Recent => {
                q.sort = Sort::Recent;
                q.limit = Some(500);
            }
            Place::Root(id) => q.root = Some(*id),
            Place::Collection(id) => q.collection = Some(*id),
            Place::Pack { root, dir } => {
                q.root = Some(*root);
                q.pack = Some(dir.to_string());
            }
            Place::All | Place::Packs | Place::Duplicates => {}
        }
        let vector: Option<Vec<f32>> = match &self.mode {
            Mode::Normal => None,
            Mode::Similar { id, .. } => self.vector_of(*id),
            Mode::File { vector, .. } | Mode::Phrase { vector, .. } => Some(vector.clone()),
        };
        if vector.is_some() {
            // Ranking replaces the text search and the sort order.
            q.text.clear();
            q.limit = None;
        }
        if matches!(self.mode, Mode::Similar { .. }) {
            // Sounds like this one anywhere in the library, not only in the
            // pack or folder it was found in. The filters still apply.
            q.root = None;
            q.pack = None;
            q.collection = None;
            q.favorites = false;
        }
        let exclude = match &self.mode {
            Mode::Similar { id, .. } => Some(*id),
            _ => None,
        };
        // A phrase is ranked by plain similarity: text vectors sit apart from
        // the sounds, so centering on the sounds' average means nothing there.
        let phrase = matches!(self.mode, Mode::Phrase { .. });
        let index = self.index.clone();
        let task = cx.background_spawn(async move {
            let result = (|| {
                let lib = Library::open(&db)?;
                if place == Place::Duplicates {
                    let groups = lib.exact_duplicates()?;
                    // The search and filters pick the groups: a group shows
                    // whole when any of its copies matches.
                    let allowed = lib.matching_ids(&q)?;
                    let ids: Vec<i64> = groups
                        .into_iter()
                        .filter(|g| g.iter().any(|id| allowed.contains(id)))
                        .flatten()
                        .collect();
                    return Ok::<_, anyhow::Error>((lib.rows(&ids)?, HashMap::new()));
                }
                let Some(v) = vector else {
                    return Ok((lib.query(&q)?, HashMap::new()));
                };
                // The closest sounds first, then only those are read; asking
                // for more than shown, since filters may drop some.
                let nearest = if phrase {
                    index.nearest_raw(&v, SIMILAR_RESULTS * 4, exclude)
                } else {
                    index.nearest(&v, SIMILAR_RESULTS * 4, exclude)
                };
                let mut candidates = q.clone();
                candidates.ids = Some(nearest.iter().map(|(id, _)| *id).collect());
                let rows = lib.query(&candidates)?;
                let (nearest, rows) = if rows.len() < SIMILAR_RESULTS {
                    // A narrow filter can eliminate every high-ranked result.
                    // Rank the full eligible set before giving up on matches.
                    let allowed = lib.matching_ids(&q)?;
                    let nearest = index.nearest_matching(
                        &v,
                        SIMILAR_RESULTS,
                        |id| Some(id) != exclude && allowed.contains(&id),
                        phrase,
                    );
                    q.ids = Some(nearest.iter().map(|(id, _)| *id).collect());
                    (nearest, lib.query(&q)?)
                } else {
                    (nearest, rows)
                };
                let by_id: HashMap<i64, Row> = rows.into_iter().map(|r| (r.id, r)).collect();
                let mut out = Vec::new();
                let mut scores = HashMap::new();
                for (id, s) in nearest {
                    if let Some(r) = by_id.get(&id) {
                        out.push(r.clone());
                        scores.insert(id, s);
                        if out.len() >= SIMILAR_RESULTS {
                            break;
                        }
                    }
                }
                Ok((out, scores))
            })();
            result.map(|(rows, scores)| {
                let row_pos: HashMap<_, _> = rows
                    .iter()
                    .enumerate()
                    .map(|(i, row)| (row.id, i))
                    .collect();
                (rows, scores, row_pos)
            })
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    cx.background_spawn(async move { drop(result) }).detach();
                    return;
                }
                match result {
                    Ok((rows, scores, row_pos)) => {
                        // Keep index construction and large deallocations off the UI thread.
                        let old_rows = std::mem::replace(&mut this.rows, rows);
                        let old_positions = std::mem::replace(&mut this.row_pos, row_pos);
                        cx.background_spawn(async move { drop((old_rows, old_positions)) })
                            .detach();
                        this.scores = scores;
                        this.loaded = true;
                    }
                    Err(e) => this.status = e.to_string().into(),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn row_index(&self, id: i64) -> Option<usize> {
        self.row_pos
            .get(&id)
            .copied()
            .filter(|&i| self.rows.get(i).is_some_and(|r| r.id == id))
    }

    pub fn selected_row(&self) -> Option<&Row> {
        self.selected
            .and_then(|id| self.row_index(id))
            .and_then(|i| self.rows.get(i))
    }

    fn search_event(&mut self, ev: &InputEvent, cx: &mut Context<Self>) {
        match ev {
            InputEvent::Changed(text) => {
                if !self.phrase_mode {
                    self.query.text = text.to_string();
                    self.mode = Mode::Normal;
                    // Wait for a pause in the typing: each search reads the
                    // whole matching list, and a word typed fast would start
                    // one per letter.
                    self.typing = self.typing.wrapping_add(1);
                    let typing = self.typing;
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(SEARCH_PAUSE).await;
                        this.update(cx, |this, cx| {
                            if this.typing == typing {
                                this.reload(cx);
                            }
                        })
                        .ok();
                    })
                    .detach();
                }
            }
            InputEvent::Submitted(text) => {
                if self.phrase_mode
                    && !text.trim().is_empty()
                    && let Some(e) = &self.engine
                {
                    self.status = format!("{}…", t(self.lang, "by_sound")).into();
                    e.embed_text(text.trim().to_string());
                    cx.notify();
                }
            }
            InputEvent::Cancelled => {
                self.search.update(cx, |i, cx| i.set_text("", cx));
                self.query.text.clear();
                self.mode = Mode::Normal;
                self.reload(cx);
            }
        }
    }

    pub fn toggle_phrase_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.phrase_mode = !self.phrase_mode;
        let placeholder = t(
            self.lang,
            if self.phrase_mode {
                "search_sound"
            } else {
                "search"
            },
        );
        self.search.update(cx, |i, cx| {
            i.set_placeholder(placeholder, cx);
            i.set_text("", cx);
        });
        self.query.text.clear();
        self.mode = Mode::Normal;
        window.focus(&self.search.read(cx).focus_handle(cx), cx);
        self.reload(cx);
    }

    pub fn set_place(&mut self, place: Place, cx: &mut Context<Self>) {
        if place != self.place {
            let old = std::mem::replace(&mut self.place, place);
            self.back.push(old);
            self.forward.clear();
        }
        self.show_place(cx);
    }

    fn show_place(&mut self, cx: &mut Context<Self>) {
        self.pack_facets = match &self.place {
            Place::Pack { root, dir } => {
                let pack = Some((*root, dir.as_ref()));
                Some(Facets {
                    instruments: self.lib.facet_in("instrument", pack).unwrap_or_default(),
                    genres: self.lib.facet_in("genre", pack).unwrap_or_default(),
                    kinds: self.lib.facet_in("kind", pack).unwrap_or_default(),
                })
            }
            _ => None,
        };
        self.mode = Mode::Normal;
        self.settings = None;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.reload(cx);
    }

    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.back.pop() {
            let old = std::mem::replace(&mut self.place, p);
            self.forward.push(old);
            self.show_place(cx);
        }
    }

    pub fn go_forward(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.forward.pop() {
            let old = std::mem::replace(&mut self.place, p);
            self.back.push(old);
            self.show_place(cx);
        }
    }

    pub fn open_pack(&mut self, root: i64, dir: &str, cx: &mut Context<Self>) {
        self.set_place(
            Place::Pack {
                root,
                dir: dir.to_string().into(),
            },
            cx,
        );
    }

    /// The pack the window shows, when it shows one.
    pub fn open_pack_info(&self) -> Option<&Pack> {
        match &self.place {
            Place::Pack { root, dir } => self
                .packs
                .iter()
                .find(|p| p.root_id == *root && p.rel == dir.as_ref()),
            _ => None,
        }
    }

    pub fn update_query(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Query)) {
        f(&mut self.query);
        self.reload(cx);
    }

    pub fn set_key_minor(&mut self, minor: bool, cx: &mut Context<Self>) {
        self.key_minor = minor;
        if let Some(k) = self.query.key.as_mut() {
            k.1 = minor;
            self.reload(cx);
        } else {
            cx.notify();
        }
    }

    pub fn clear_filters(&mut self, cx: &mut Context<Self>) {
        let q = std::mem::take(&mut self.query);
        self.query = Query {
            text: q.text,
            sort: q.sort,
            desc: q.desc,
            shuffle: q.shuffle,
            ..Default::default()
        };
        self.clear_bpm_inputs(cx);
        self.reload(cx);
    }

    /// Picks the order of the list. Picking the one in use turns it around,
    /// the way a column header does; a new shuffle each time for random.
    pub fn set_sort(&mut self, sort: Sort, cx: &mut Context<Self>) {
        self.sort_menu = false;
        self.update_query(cx, |q| {
            if sort == Sort::Random {
                q.shuffle = q.shuffle.wrapping_add(1_000_003);
                q.desc = false;
            } else if q.sort == sort {
                q.desc = !q.desc;
            } else {
                q.desc = false;
            }
            q.sort = sort;
        });
    }

    pub fn set_desc(&mut self, desc: bool, cx: &mut Context<Self>) {
        self.sort_menu = false;
        self.update_query(cx, |q| q.desc = desc);
    }

    /// One tempo: a sample counts within half a BPM of it.
    pub fn set_exact_bpm(&mut self, bpm: Option<f32>, cx: &mut Context<Self>) {
        self.update_query(cx, |q| {
            q.bpm_min = bpm.map(|b| b - 0.5);
            q.bpm_max = bpm.map(|b| b + 0.5);
        });
    }

    /// The exact BPM one up or down, from what is typed or 120.
    pub fn step_exact_bpm(&mut self, by: f32, cx: &mut Context<Self>) {
        let now = parse_bpm(&self.bpm_exact_input.read(cx).text()).unwrap_or(120.0 - by);
        let next = (now + by).clamp(20.0, 400.0).round();
        self.bpm_exact_input
            .update(cx, |i, cx| i.set_text(format!("{next}"), cx));
        self.set_exact_bpm(Some(next), cx);
    }

    /// Switches the BPM filter between one tempo and a range, starting clean.
    pub fn set_bpm_exact(&mut self, exact: bool, cx: &mut Context<Self>) {
        if self.bpm_exact == exact {
            return;
        }
        self.bpm_exact = exact;
        self.clear_bpm_inputs(cx);
        self.update_query(cx, |q| {
            q.bpm_min = None;
            q.bpm_max = None;
        });
    }

    pub fn clear_bpm_inputs(&mut self, cx: &mut Context<Self>) {
        for input in [
            &self.bpm_exact_input,
            &self.bpm_from_input,
            &self.bpm_to_input,
        ] {
            input.update(cx, |i, cx| i.set_text("", cx));
        }
    }

    /// Writes keys with flats (Bb) or sharps (A#).
    pub fn set_flats(&mut self, flats: bool, cx: &mut Context<Self>) {
        FLATS.store(flats, Ordering::Relaxed);
        let _ = self.lib.set_setting("flats", if flats { "1" } else { "0" });
        cx.notify();
    }

    pub fn open_settings(&mut self, section: Section, cx: &mut Context<Self>) {
        self.settings = Some(section);
        self.sort_menu = false;
        if section == Section::Library {
            self.measure_disk(cx);
        }
        cx.notify();
    }

    pub fn exit_mode(&mut self, cx: &mut Context<Self>) {
        self.mode = Mode::Normal;
        self.reload(cx);
    }

    // ---- playing and selecting --------------------------------------------

    pub fn select(&mut self, id: i64, play: bool, cx: &mut Context<Self>) {
        if self.selected != Some(id) {
            self.selection = None;
            self.correcting = None;
        }
        self.selected = Some(id);
        if let Some(r) = self.row_index(id).and_then(|i| self.rows.get(i)) {
            self.player_row = Some(r.clone());
        }
        self.waveform = self.lib.waveform(id).ok().flatten().map(|w| (id, w));
        if self.waveform.is_none() {
            self.draw_wave_now(id, cx);
        }
        if let Some(ix) = self.row_index(id) {
            self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
        }
        if play && self.autoplay {
            self.play(id, cx);
        }
        cx.notify();
    }

    /// Reads a sample the analysis hasn't reached yet, for the player's
    /// waveform. Only kept while it's selected; the analysis stores its own.
    fn draw_wave_now(&mut self, id: i64, cx: &mut Context<Self>) {
        let Some(path) = self
            .row_index(id)
            .and_then(|i| self.rows.get(i))
            .map(|r| r.path.clone())
        else {
            return;
        };
        let task = cx.background_spawn(async move {
            let audio = audio::decode_mono(&path, Some(300.0)).ok()?;
            Some(soundcrate_core::analysis::waveform_peaks(
                &audio.samples,
                engine::WAVEFORM_POINTS,
            ))
        });
        cx.spawn(async move |this, cx| {
            if let Some(peaks) = task.await {
                this.update(cx, |this, cx| {
                    if this.selected == Some(id) && this.waveform.is_none() {
                        this.waveform = Some((id, peaks));
                        cx.notify();
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    pub fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        self.player.set_volume(volume);
        let _ = self
            .lib
            .set_setting("volume", &format!("{:.2}", self.player.volume()));
        cx.notify();
    }

    pub fn play(&mut self, id: i64, cx: &mut Context<Self>) {
        let Some(row) = self
            .row_index(id)
            .and_then(|i| self.rows.get(i))
            .cloned()
            .or_else(|| self.player_row.clone().filter(|r| r.id == id))
        else {
            return;
        };
        self.preview_generation = self.preview_generation.wrapping_add(1);
        let generation = self.preview_generation;
        let adjust = self.adjustment(&row);
        let section = self.selection.filter(|_| self.selected == Some(id));
        self.played_section = section;
        if adjust.is_none() && section.is_none() {
            self.prepared = None;
            match self.player.play_file(&row.path, row.duration) {
                Ok(()) => {
                    if let Some(f) = self.seek_after.take() {
                        self.player.seek(f);
                    }
                    self.playing = Some(id);
                    self.status = SharedString::default();
                }
                Err(e) => {
                    self.playing = None;
                    self.status = format!("{} {}: {e}", t(self.lang, "cant_play"), row.name).into();
                }
            }
            cx.notify();
            return;
        }
        // A version in the project's key and tempo, or a section: made in
        // the background (a few tens of ms), then played and kept as a file
        // to drag.
        let (semis, ratio) = adjust.unwrap_or((0.0, 1.0));
        let path = row.path.clone();
        let out = prepared_path(
            &engine::data_dir(),
            (row.id, &row.path, &row.name),
            adjust.is_some().then(|| self.project_label()),
            adjust,
            section,
        );
        let task = cx.background_spawn(async move {
            let mut audio: PlanarAudio = audio::decode_planar(&path)?;
            if let Some((a, b)) = section {
                let len = audio.channels.first().map_or(0, Vec::len) as f64
                    / f64::from(audio.sample_rate);
                audio = stretch::slice(&audio, f64::from(a) * len, f64::from(b) * len);
            }
            if semis != 0.0 || (ratio - 1.0).abs() > 0.001 {
                audio = stretch::adjust(&audio, semis, ratio);
            }
            if let Some(dir) = out.parent() {
                std::fs::create_dir_all(dir)?;
            }
            stretch::write_wav(&out, &audio)?;
            Ok::<_, anyhow::Error>((audio, out))
        });
        self.player.stop();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if this.preview_generation != generation {
                    // An older preparation must not replace a newer preview.
                    cx.background_spawn(async move { drop(result) }).detach();
                    return;
                }
                let lang = this.lang;
                match result {
                    Ok((audio, out)) => {
                        this.prepared = Some(Prepared { id, path: out });
                        match this.player.play_buffer(&audio) {
                            Ok(()) => {
                                if let Some(f) = this.seek_after.take() {
                                    this.player.seek(f);
                                }
                                this.playing = Some(id);
                                this.status = SharedString::default();
                            }
                            Err(e) => {
                                this.status =
                                    format!("{} {}: {e}", t(lang, "cant_play"), row.name).into()
                            }
                        }
                    }
                    Err(e) => {
                        this.status = format!("{} {}: {e}", t(lang, "cant_play"), row.name).into()
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Semitones and speed that bring a sample to the project's key and
    /// tempo, when "play in the project" is on and there is something to change.
    pub fn adjustment(&self, row: &Row) -> Option<(f32, f32)> {
        if !self.match_project {
            return None;
        }
        let mut semis = 0;
        if let Some((pt, pm)) = self.project_key {
            // A melodic loop moves its key; a one shot with a clear note
            // (808, bass) moves that note to the project's root.
            if let Some((st, sm)) = row.key {
                let from = if sm == pm {
                    st
                } else {
                    soundcrate_core::db::relative_key(st, sm).0
                };
                semis = stretch::semitones_between(from, pt);
            } else if let Some(note) = row.root_note
                && row.kind == Some(Kind::OneShot)
            {
                semis = stretch::semitones_between(note % 12, pt);
            }
        }
        let mut ratio = 1.0;
        if let (Some(p), Some(b), Some(Kind::Loop)) = (self.project_bpm, row.bpm, row.kind)
            && b > 0.0
        {
            // 70 and 140 BPM loops both fit a 140 project; take the closest.
            ratio = [p / b, p / (2.0 * b), 2.0 * p / b]
                .into_iter()
                .min_by(|x, y| x.ln().abs().total_cmp(&y.ln().abs()))
                .unwrap_or(1.0)
                .clamp(0.5, 2.0);
        }
        (semis != 0 || (ratio - 1.0).abs() > 0.001).then_some((semis as f32, ratio))
    }

    pub fn project_label(&self) -> String {
        let mut parts = Vec::new();
        if let Some(b) = self.project_bpm {
            parts.push(format!("{b} BPM"));
        }
        if let Some((tonic, minor)) = self.project_key {
            parts.push(key_label(tonic, minor));
        }
        parts.join(" ")
    }

    /// Where the playhead is on the whole file's waveform, 0 to 1. A cut
    /// plays as its own short sound, so its progress is placed inside it.
    pub fn play_position(&self) -> Option<f32> {
        Some(place_in_section(
            self.player.progress()?,
            self.played_section,
        ))
    }

    /// A sample the window shows, in the list or in the player.
    fn shown_row(&self, id: i64) -> Option<&Row> {
        self.rows
            .iter()
            .find(|r| r.id == id)
            .or_else(|| self.player_row.as_ref().filter(|r| r.id == id))
    }

    /// Space: pauses and goes on with the sample playing, as in Splice. A
    /// sample selected while another plays starts instead.
    pub fn toggle_play(&mut self, cx: &mut Context<Self>) {
        let this_one = self.selected.is_none() || self.playing == self.selected;
        if self.player.is_playing() && this_one {
            self.player.toggle_pause();
            cx.notify();
        } else if let Some(id) = self.selected {
            self.play(id, cx);
        }
    }

    /// The sample `id` is sounding now: playing and not paused.
    pub fn sounding(&self, id: i64) -> bool {
        self.playing == Some(id) && self.player.is_playing() && !self.player.is_paused()
    }

    pub fn toggle_favorite(&mut self, id: i64, cx: &mut Context<Self>) {
        // The sample may be only in the player now, after a change of page.
        let on = !self.shown_row(id).is_some_and(|r| r.favorite);
        if self.lib.set_favorite(id, on).is_ok() {
            if let Some(r) = self.row_index(id).and_then(|i| self.rows.get_mut(i)) {
                r.favorite = on;
            }
            if let Some(r) = self.player_row.as_mut().filter(|r| r.id == id) {
                r.favorite = on;
            }
            if self.place == Place::Favorites {
                self.reload(cx);
            }
            cx.notify();
        }
    }

    /// A sample's vector, from the index or among those still waiting to go
    /// in.
    fn vector_of(&self, id: i64) -> Option<Vec<f32>> {
        self.index.vector(id).or_else(|| {
            self.vector_backlog
                .iter()
                .rev()
                .find(|(i, _)| *i == id)
                .map(|(_, v)| v.clone())
        })
    }

    pub fn find_similar(&mut self, id: i64, cx: &mut Context<Self>) {
        let row = self.row_index(id).and_then(|i| self.rows.get(i));
        let name = row.map(|r| r.name.clone()).unwrap_or_default();
        if let Some(v) = self.vector_of(id) {
            self.show_similar(id, name, v, cx);
            return;
        }
        // Not heard yet: hear it now, ahead of the rest.
        if self.model == ModelState::Ready
            && let (Some(engine), Some(path)) = (&self.engine, row.map(|r| r.path.clone()))
        {
            engine.embed_sample(id, path);
            self.status = format!("{} {name}…", t(self.lang, "hearing")).into();
            self.hearing = Some((id, name));
        } else {
            self.status = match self.model {
                // Still on its way: say so rather than send to Settings.
                ModelState::Loading | ModelState::Downloading(..) => t(self.lang, "models_loading"),
                _ => t(self.lang, "need_model"),
            }
            .into();
        }
        cx.notify();
    }

    fn show_similar(&mut self, id: i64, name: String, vector: Vec<f32>, cx: &mut Context<Self>) {
        if !self.index.contains(id) {
            self.vector_backlog.push((id, vector));
        }
        self.mode = Mode::Similar { id, name };
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.reload(cx);
    }

    pub fn row_pressed(
        &mut self,
        ix: usize,
        position: Point<Pixels>,
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.rows.get(ix).map(|r| r.id) else {
            return;
        };
        let anchor = self.selected.and_then(|s| self.row_index(s));
        self.marked = pick(&self.rows, &self.marked, anchor, ix, modifiers, cx);
        let picking = modifiers.shift || modifiers.secondary(cx);
        self.press = Some((id, position));
        // Picking several only selects; a plain press plays as before.
        self.select(id, !picking, cx);
        if self.marked.len() > 1 {
            self.status = format!("{} {}", self.marked.len(), t(self.lang, "picked")).into();
        }
    }

    /// The samples an action on `id` applies to: every picked one when `id`
    /// is among them, or `id` alone.
    pub fn acting_on(&self, id: i64) -> Vec<i64> {
        if self.marked.len() > 1 && self.marked.contains(&id) {
            self.marked.clone()
        } else {
            vec![id]
        }
    }

    pub(crate) fn mouse_moved(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.volume_drag {
            if event.pressed_button == Some(MouseButton::Left) {
                self.volume_at(event.position, cx);
            } else {
                self.volume_drag = false;
            }
            return;
        }
        if event.pressed_button == Some(MouseButton::Left) && self.handle_moved(window, cx) {
            return;
        }
        if let Some(start) = self.selecting {
            if event.pressed_button == Some(MouseButton::Left) {
                if let Some(f) = self.wave_fraction(event.position) {
                    self.selection = Some((start.min(f), start.max(f)));
                    cx.notify();
                }
            } else {
                self.selecting = None;
            }
            return;
        }
        let Some((id, start)) = self.press else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.press = None;
            return;
        }
        let dx = f32::from(event.position.x - start.x);
        let dy = f32::from(event.position.y - start.y);
        if dx.abs() + dy.abs() < DRAG_START {
            return;
        }
        self.press = None;
        // Rows drag the original files, every picked one together. The
        // detail panel's handle drags the prepared version.
        let rows: Vec<&Row> = self
            .acting_on(id)
            .into_iter()
            .filter_map(|id| {
                self.rows
                    .iter()
                    .chain(self.player_row.as_ref())
                    .find(|r| r.id == id)
            })
            .collect();
        let Some(first) = rows.first() else {
            return;
        };
        let name = if rows.len() > 1 {
            format!("{} {}", rows.len(), t(self.lang, "samples"))
        } else {
            first.name.clone()
        };
        let paths = rows.iter().map(|r| r.path.clone()).collect();
        drag_out::start(paths, name, window, cx);
    }

    /// Starts dragging the prepared version (project key and tempo, or a
    /// section), from the detail panel's handle.
    pub fn handle_pressed(&mut self, cx: &mut Context<Self>) {
        self.press = None;
        self.handle_press = true;
        cx.notify();
    }

    fn handle_moved(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.handle_press {
            return false;
        }
        self.handle_press = false;
        if let Some(p) = self.prepared.clone() {
            let name = file_label(&p.path);
            drag_out::start(vec![p.path], name, window, cx);
        }
        true
    }

    pub fn drag_finished(
        &mut self,
        name: &str,
        outcome: drag_out::Outcome,
        cx: &mut Context<Self>,
    ) {
        use drag_out::Outcome::*;
        self.status = match outcome {
            Dropped => format!("{name} {}", t(self.lang, "dropped")),
            Cancelled => t(self.lang, "drag_cancelled").to_string(),
            Unknown => name.to_string(),
            Failed(e) => format!("{} {name}: {e}", t(self.lang, "cant_drag")),
            Copied => t(self.lang, "linux_drag").to_string(),
        }
        .into();
        cx.notify();
    }

    // ---- waveform section ---------------------------------------------------

    fn wave_fraction(&self, p: Point<Pixels>) -> Option<f32> {
        let b = self.wave_bounds.get()?;
        let w = f32::from(b.size.width);
        if w <= 0.0 {
            return None;
        }
        Some((f32::from(p.x - b.origin.x) / w).clamp(0.0, 1.0))
    }

    pub fn wave_down(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(f) = self.wave_fraction(p) {
            self.selecting = Some(f);
            self.selection = None;
            cx.notify();
        }
    }

    /// A press on the volume slider sets the volume there and follows the
    /// mouse until it is let go.
    pub fn volume_pressed(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        self.volume_drag = true;
        self.volume_at(p, cx);
    }

    fn volume_at(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(b) = self.volume_bounds.get() else {
            return;
        };
        let w = f32::from(b.size.width);
        if w > 0.0 {
            let f = (f32::from(p.x - b.origin.x) / w).clamp(0.0, 1.0);
            self.set_volume(f, cx);
        }
    }

    /// The speaker icon turns the sound off, and back on at the old level.
    pub fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        let v = self.player.volume();
        if v > 0.0 {
            self.volume_before_mute = v;
            self.set_volume(0.0, cx);
        } else {
            let back = if self.volume_before_mute > 0.0 {
                self.volume_before_mute
            } else {
                0.8
            };
            self.set_volume(back, cx);
        }
    }

    pub fn wave_up(&mut self, cx: &mut Context<Self>) {
        self.volume_drag = false;
        self.handle_press = false;
        let Some(start) = self.selecting.take() else {
            return;
        };
        let Some(id) = self.selected else {
            return;
        };
        // A click without a drag jumps there; a drag picks a section.
        if self.selection.is_none_or(|(a, b)| b - a < 0.01) {
            self.selection = None;
            // A section playing is its own short sound; the whole one
            // starts again instead.
            if self.playing == Some(id)
                && self.prepared.is_none()
                && self.player.is_playing()
                && self.player.seek(start)
            {
                cx.notify();
                return;
            }
            self.seek_after = Some(start);
        }
        self.play(id, cx);
    }

    // ---- labels, collections, settings -------------------------------------

    fn refresh_row(&mut self, id: i64) {
        if self.player_row.as_ref().is_some_and(|r| r.id == id) {
            self.player_row = self.lib.row(id).ok().flatten();
        }
        if let (Some(fresh), Some(slot)) = (
            self.lib.row(id).ok().flatten(),
            self.row_index(id).and_then(|i| self.rows.get_mut(i)),
        ) {
            *slot = fresh;
        }
    }

    pub fn correct(
        &mut self,
        id: i64,
        field: &'static str,
        value: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let r = match field {
            "instrument" => self.lib.set_user_instrument(id, value),
            _ => self.lib.set_user_genre(id, value),
        };
        if let Err(e) = r {
            self.status = e.to_string().into();
        }
        self.correcting = None;
        if let Some(e) = &self.engine {
            e.classify();
        }
        self.refresh_sidebar();
        self.refresh_row(id);
        cx.notify();
    }

    pub fn set_kind(&mut self, id: i64, kind: Kind, cx: &mut Context<Self>) {
        let _ = self.lib.set_user_kind(id, kind);
        self.refresh_row(id);
        cx.notify();
    }

    pub fn toggle_in_collection(&mut self, collection: i64, id: i64, cx: &mut Context<Self>) {
        let inside = self
            .lib
            .collections_of(id)
            .unwrap_or_default()
            .contains(&collection);
        for id in self.acting_on(id) {
            let _ = if inside {
                self.lib.remove_from_collection(collection, id)
            } else {
                self.lib.add_to_collection(collection, id)
            };
        }
        self.refresh_sidebar();
        if self.place == Place::Collection(collection) {
            self.reload(cx);
        }
        cx.notify();
    }

    pub fn start_new_collection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| TextInput::new(t(self.lang, "collection_name"), cx));
        cx.subscribe(&input, |this: &mut Self, _, ev: &InputEvent, cx| match ev {
            InputEvent::Submitted(name) if !name.trim().is_empty() => {
                if let Ok(id) = this.lib.create_collection(name.trim())
                    && let Some(sel) = this.selected
                {
                    let _ = this.lib.add_to_collection(id, sel);
                }
                this.collection_input = None;
                this.refresh_sidebar();
                cx.notify();
            }
            InputEvent::Cancelled | InputEvent::Submitted(_) => {
                this.collection_input = None;
                cx.notify();
            }
            InputEvent::Changed(_) => {}
        })
        .detach();
        window.focus(&input.read(cx).focus_handle(cx), cx);
        self.collection_input = Some(input);
        cx.notify();
    }

    pub fn delete_collection(&mut self, id: i64, cx: &mut Context<Self>) {
        let _ = self.lib.delete_collection(id);
        if self.place == Place::Collection(id) {
            self.place = Place::All;
            self.back.clear();
            self.forward.clear();
            self.reload(cx);
        }
        self.refresh_sidebar();
        cx.notify();
    }

    pub fn add_folder(&mut self, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some(t(self.lang, "add_folder").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = answer.await {
                this.update(cx, |this, cx| {
                    for p in paths {
                        this.add_root(&p, cx);
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    pub fn add_root(&mut self, path: &Path, cx: &mut Context<Self>) {
        match self.lib.add_root(path) {
            Ok(id) => {
                self.status = format!("{} {}…", t(self.lang, "scanning"), path.display()).into();
                if let Some(e) = &self.engine {
                    e.scan(id);
                }
                self.refresh_sidebar();
            }
            Err(e) => {
                self.status = match e.downcast_ref::<soundcrate_core::db::RootOverlap>() {
                    Some(soundcrate_core::db::RootOverlap::Inside(n)) => {
                        format!("{} {n}.", t(self.lang, "folder_inside")).into()
                    }
                    Some(soundcrate_core::db::RootOverlap::Holds(n)) => {
                        format!("{} {n}.", t(self.lang, "folder_holds")).into()
                    }
                    None => e.to_string().into(),
                }
            }
        }
        cx.notify();
    }

    /// Asks before forgetting a library folder: its favourites, collections
    /// and analysis go with it, and a big one takes a while to read again.
    pub fn confirm_remove_root(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let lang = self.lang;
        let name = self
            .roots
            .iter()
            .find(|r| r.id == id)
            .map(|r| r.name.clone())
            .unwrap_or_default();
        let question = format!("{} \u{201c}{name}\u{201d}?", t(lang, "remove_folder_q"));
        let answer = window.prompt(
            gpui::PromptLevel::Warning,
            &question,
            Some(t(lang, "remove_folder_detail")),
            &[t(lang, "remove"), t(lang, "cancel")],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(0) {
                this.update(cx, |this, cx| this.remove_root(id, cx)).ok();
            }
        })
        .detach();
    }

    pub fn remove_root(&mut self, id: i64, cx: &mut Context<Self>) {
        if self.place == Place::Root(id)
            || matches!(self.place, Place::Pack { root, .. } if root == id)
        {
            self.place = Place::All;
            self.back.clear();
            self.forward.clear();
        }
        // Forgetting a big folder deletes hundreds of thousands of rows:
        // seconds of work that must not freeze the window.
        self.library_job(t(self.lang, "removing_folder"), cx, move |lib| {
            lib.remove_root(id)
        });
    }

    /// Runs a long change to the library in the background, with a word in
    /// the status line, then shows the result.
    fn library_job(
        &mut self,
        status: &'static str,
        cx: &mut Context<Self>,
        job: impl FnOnce(&mut Library) -> anyhow::Result<()> + Send + 'static,
    ) {
        self.status = status.into();
        cx.notify();
        let db = self.db_path.clone();
        let task = cx.background_spawn(async move { job(&mut Library::open(&db)?) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.status = match result {
                    Ok(()) => SharedString::default(),
                    Err(e) => e.to_string().into(),
                };
                this.refresh_sidebar();
                this.reload(cx);
            })
            .ok();
        })
        .detach();
    }

    pub fn choose_models(&mut self, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t(self.lang, "choose_models").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = answer.await
                && let Some(dir) = paths.pop()
            {
                this.update(cx, |this, cx| {
                    let _ = this.lib.set_setting("models_dir", &dir.to_string_lossy());
                    if let Some(e) = &this.engine {
                        e.reload_model();
                    }
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    pub fn models_dir(&self) -> PathBuf {
        engine::models_dir(&self.lib)
    }

    pub fn set_lang(&mut self, lang: Lang, cx: &mut Context<Self>) {
        self.lang = lang;
        menus::set(cx, lang, self.theme);
        let _ = self.lib.set_setting("lang", lang.code());
        let placeholder = t(
            lang,
            if self.phrase_mode {
                "search_sound"
            } else {
                "search"
            },
        );
        self.search
            .update(cx, |i, cx| i.set_placeholder(placeholder, cx));
        // The BPM range fields were made in the old language.
        for (input, key) in [(&self.bpm_from_input, "from"), (&self.bpm_to_input, "to")] {
            input.update(cx, |i, cx| i.set_placeholder(t(lang, key), cx));
        }
        cx.notify();
    }

    pub fn set_project_bpm(&mut self, bpm: Option<f32>, cx: &mut Context<Self>) {
        let bpm = bpm.filter(|b| (20.0..=400.0).contains(b));
        self.project_bpm = bpm;
        let _ = self.lib.set_setting(
            "project_bpm",
            &bpm.map(|b| b.to_string()).unwrap_or_default(),
        );
        self.prepared = None;
        cx.notify();
    }

    pub fn set_project_key(&mut self, key: Option<(u8, bool)>, cx: &mut Context<Self>) {
        self.project_key = key;
        let v = key
            .map(|(t, m)| format!("{t}:{}", u8::from(m)))
            .unwrap_or_default();
        let _ = self.lib.set_setting("project_key", &v);
        self.prepared = None;
        cx.notify();
    }

    pub fn toggle_match_project(&mut self, cx: &mut Context<Self>) {
        self.match_project = !self.match_project;
        let _ = self
            .lib
            .set_setting("match_project", if self.match_project { "1" } else { "0" });
        self.prepared = None;
        if self.match_project && self.project_bpm.is_none() && self.project_key.is_none() {
            // Nothing to match yet: show where the project's BPM and key go.
            self.settings = Some(Section::Project);
        }
        cx.notify();
    }

    pub fn toggle_pause(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = &self.engine {
            e.set_paused(!e.paused());
        }
        cx.notify();
    }

    pub fn paused(&self) -> bool {
        self.engine.as_ref().is_some_and(Engine::paused)
    }

    pub fn purge_missing(&mut self, cx: &mut Context<Self>) {
        self.library_job(t(self.lang, "cleaning_up"), cx, |lib| {
            lib.purge_missing().map(drop)
        });
    }

    pub fn dropped(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        for p in paths.paths() {
            if p.is_dir() {
                self.add_root(p, cx);
            } else if soundcrate_core::scan::is_audio(p) {
                if self.model == ModelState::Ready
                    && let Some(e) = &self.engine
                {
                    e.embed_file(p.clone());
                } else {
                    self.status = t(self.lang, "need_model").into();
                }
                break;
            }
        }
        cx.notify();
    }

    // ---- keyboard -----------------------------------------------------------

    pub(crate) fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let ix = self
            .selected
            .and_then(|id| self.row_index(id))
            .map_or(0, |i| {
                (i as isize + delta).clamp(0, self.rows.len() as isize - 1) as usize
            });
        let id = self.rows[ix].id;
        self.select(id, true, cx);
    }

    pub(crate) fn up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<Self>) {
        self.arrow(-1, window, cx);
    }

    pub(crate) fn down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<Self>) {
        self.arrow(1, window, cx);
    }

    /// The arrows walk the list from the search box too, as in Splice. They
    /// take the focus out of the box, so Space, F and S then play,
    /// favourite and find similar instead of typing. In any other field
    /// (BPM, a collection's name) the arrows stay with the field.
    fn arrow(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let focused =
            |input: &Entity<TextInput>| input.read(cx).focus_handle(cx).is_focused(window);
        let other_field = [
            &self.bpm_input,
            &self.bpm_exact_input,
            &self.bpm_from_input,
            &self.bpm_to_input,
        ]
        .into_iter()
        .chain(self.collection_input.as_ref())
        .any(focused);
        if other_field {
            cx.propagate();
            return;
        }
        if focused(&self.search) {
            window.focus(&self.focus, cx);
        }
        self.step(delta, cx);
    }

    pub(crate) fn play_pause(&mut self, _: &PlayPause, _: &mut Window, cx: &mut Context<Self>) {
        self.toggle_play(cx);
    }

    pub(crate) fn seek_back(&mut self, _: &SeekBack, _: &mut Window, cx: &mut Context<Self>) {
        if self.player.nudge(-SEEK_STEP) {
            cx.notify();
        }
    }

    pub(crate) fn seek_forward(&mut self, _: &SeekForward, _: &mut Window, cx: &mut Context<Self>) {
        if self.player.nudge(SEEK_STEP) {
            cx.notify();
        }
    }

    pub(crate) fn page_up(&mut self, _: &PageUp, _: &mut Window, cx: &mut Context<Self>) {
        self.step(-(PAGE_ROWS as isize), cx);
    }

    pub(crate) fn page_down(&mut self, _: &PageDown, _: &mut Window, cx: &mut Context<Self>) {
        self.step(PAGE_ROWS as isize, cx);
    }

    pub(crate) fn first(&mut self, _: &First, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.rows.first().map(|r| r.id) {
            self.select(id, true, cx);
        }
    }

    pub(crate) fn last(&mut self, _: &Last, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.rows.last().map(|r| r.id) {
            self.select(id, true, cx);
        }
    }

    pub(crate) fn favorite_action(
        &mut self,
        _: &ToggleFavorite,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.selected {
            let ids = self.acting_on(id);
            if ids.len() > 1 {
                self.favorite_all(&ids, cx);
            } else {
                self.toggle_favorite(id, cx);
            }
        }
    }

    /// Favourites every picked sample, or takes them all out when every one
    /// already is.
    fn favorite_all(&mut self, ids: &[i64], cx: &mut Context<Self>) {
        let all_on = ids.iter().all(|id| {
            self.rows
                .iter()
                .find(|r| r.id == *id)
                .is_some_and(|r| r.favorite)
        });
        for &id in ids {
            if self.lib.set_favorite(id, !all_on).is_ok()
                && let Some(r) = self.rows.iter_mut().find(|r| r.id == id)
            {
                r.favorite = !all_on;
            }
        }
        if self.place == Place::Favorites {
            self.reload(cx);
        }
        cx.notify();
    }

    pub(crate) fn similar_action(
        &mut self,
        _: &FindSimilar,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.selected {
            self.find_similar(id, cx);
        }
    }

    pub(crate) fn focus_search(
        &mut self,
        _: &FocusSearch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.search.read(cx).focus_handle(cx), cx);
    }

    pub(crate) fn escape(&mut self, _: &Escape, _: &mut Window, cx: &mut Context<Self>) {
        if self.sort_menu || self.filter_menu.is_some() || self.row_menu.is_some() {
            self.sort_menu = false;
            self.filter_menu = None;
            self.row_menu = None;
            self.correcting = None;
        } else if self.settings.is_some() {
            self.settings = None;
        } else if self.correcting.is_some() {
            self.correcting = None;
        } else if self.marked.len() > 1 {
            self.marked.clear();
        } else if !matches!(self.mode, Mode::Normal) {
            self.exit_mode(cx);
        }
        cx.notify();
    }
}

fn mini_wave_peaks(peaks: &[(f32, f32)]) -> Vec<f32> {
    const BARS: usize = 64;
    if peaks.is_empty() {
        return Vec::new();
    }
    let n = peaks.len();
    (0..BARS)
        .map(|bar| {
            let start = bar * n / BARS;
            let end = ((bar + 1) * n / BARS).clamp(start + 1, n);
            peaks[start..end]
                .iter()
                .map(|(lo, hi)| lo.abs().max(hi.abs()))
                .fold(0.0f32, f32::max)
        })
        .collect()
}

const SHARPS: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];
const FLAT_NAMES: [&str; 12] = [
    "C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B",
];

/// Whether keys are written with flats, as the user picked in the filters.
static FLATS: AtomicBool = AtomicBool::new(false);

pub fn flats() -> bool {
    FLATS.load(Ordering::Relaxed)
}

/// "Am", "F#", "Bbm".
pub fn key_label(tonic: u8, minor: bool) -> String {
    format!("{}{}", note_label(tonic), if minor { "m" } else { "" })
}

pub fn note_label(tonic: u8) -> &'static str {
    let names = if flats() { &FLAT_NAMES } else { &SHARPS };
    names[tonic as usize % 12]
}

/// A tempo as typed: "140", "92,5". Anything outside 20 to 400 is no tempo.
pub fn parse_bpm(text: &str) -> Option<f32> {
    text.trim()
        .replace(',', ".")
        .parse()
        .ok()
        .filter(|b| (20.0..=400.0).contains(b))
}

fn file_label(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Where a prepared version is written: the app's data folder, which the
/// system doesn't clear, so a clip dragged into a project keeps its audio.
/// The name says what changed, since the DAW shows it. A short code from the
/// sample and the change keeps two versions from ever sharing a file: a
/// "Kick 01" from another pack, or another cut of the same loop, gets its own.
fn prepared_path(
    data: &Path,
    (id, path, name): (i64, &Path, &str),
    project: Option<String>,
    adjust: Option<(f32, f32)>,
    section: Option<(f32, f32)>,
) -> PathBuf {
    use sha2::{Digest, Sha256};
    let mut name = name.to_string();
    if let Some(p) = project.filter(|p| !p.is_empty()) {
        name.push_str(&format!(" ({p})"));
    }
    if section.is_some() {
        name.push_str(" (cut)");
    }
    let name: String = name
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let key = format!(
        "{}|{}|{:?}|{:?}",
        id,
        path.display(),
        adjust.map(|(a, b)| (a.to_bits(), b.to_bits())),
        section.map(|(a, b)| (a.to_bits(), b.to_bits())),
    );
    let code: String = Sha256::digest(key.as_bytes())[..3]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    data.join("Prepared").join(format!("{name} {code}.wav"))
}

/// The samples picked after a press on row `ix`: Cmd (Ctrl) adds or takes
/// out one, Shift takes every row from the selected one to it, and a plain
/// press on a row that isn't picked starts over.
fn pick(
    rows: &[Row],
    marked: &[i64],
    anchor: Option<usize>,
    ix: usize,
    modifiers: Modifiers,
    cx: &App,
) -> Vec<i64> {
    pick_rows(
        &rows.iter().map(|r| r.id).collect::<Vec<_>>(),
        marked,
        anchor,
        ix,
        modifiers.shift,
        modifiers.secondary(cx),
    )
}

fn pick_rows(
    ids: &[i64],
    marked: &[i64],
    anchor: Option<usize>,
    ix: usize,
    shift: bool,
    toggle: bool,
) -> Vec<i64> {
    let id = ids[ix];
    if shift && let Some(a) = anchor {
        let (lo, hi) = (a.min(ix), a.max(ix));
        return ids[lo..=hi].to_vec();
    }
    if toggle {
        let mut out = marked.to_vec();
        if out.is_empty()
            && let Some(a) = anchor
        {
            out.push(ids[a]);
        }
        if let Some(i) = out.iter().position(|m| *m == id) {
            out.remove(i);
        } else {
            out.push(id);
        }
        return out;
    }
    // A plain press on a picked row keeps them, to drag them all.
    if marked.len() > 1 && marked.contains(&id) {
        return marked.to_vec();
    }
    Vec::new()
}

/// Progress through what plays, as a place on the whole file.
fn place_in_section(p: f32, section: Option<(f32, f32)>) -> f32 {
    match section {
        Some((a, b)) => a + p * (b - a),
        None => p,
    }
}

fn bind_keys(cx: &mut App) {
    text_input::bind_keys(cx);
    let list = Some("Browser");
    let not_typing = Some("Browser && !TextInput");
    cx.bind_keys([
        KeyBinding::new("up", Up, list),
        KeyBinding::new("down", Down, list),
        KeyBinding::new("space", PlayPause, not_typing),
        KeyBinding::new("f", ToggleFavorite, not_typing),
        KeyBinding::new("s", FindSimilar, not_typing),
        KeyBinding::new("escape", Escape, not_typing),
        KeyBinding::new("left", SeekBack, not_typing),
        KeyBinding::new("right", SeekForward, not_typing),
        KeyBinding::new("pageup", PageUp, not_typing),
        KeyBinding::new("pagedown", PageDown, not_typing),
        KeyBinding::new("home", First, not_typing),
        KeyBinding::new("end", Last, not_typing),
    ]);
    // Cmd on a Mac, Ctrl elsewhere.
    macro_rules! m {
        ($key:literal) => {
            if cfg!(target_os = "macos") {
                concat!("cmd-", $key)
            } else {
                concat!("ctrl-", $key)
            }
        };
    }
    cx.bind_keys([
        KeyBinding::new(m!(","), OpenSettings, None),
        KeyBinding::new(m!("q"), Quit, None),
        KeyBinding::new(m!("o"), AddFolder, None),
        KeyBinding::new(m!("n"), NewCollection, None),
        KeyBinding::new(m!("r"), RevealSample, None),
        KeyBinding::new(m!("1"), ShowSounds, None),
        KeyBinding::new(m!("2"), ShowPacks, None),
        KeyBinding::new(m!("3"), ShowFavorites, None),
        KeyBinding::new(m!("up"), VolumeUp, list),
        KeyBinding::new(m!("down"), VolumeDown, list),
    ]);
    if cfg!(target_os = "macos") {
        cx.bind_keys([
            KeyBinding::new("cmd-h", Hide, None),
            KeyBinding::new("alt-cmd-h", HideOthers, None),
        ]);
    }
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    let search = KeyBinding::load(
        "secondary-f",
        Box::new(FocusSearch),
        Some(Rc::new(
            gpui::KeyBindingContextPredicate::parse("Browser").expect("valid context"),
        )),
        false,
        None,
        cx,
    )
    .expect("valid keystroke");
    cx.bind_keys([search]);
}

fn main() {
    // `soundcrate-desktop --smoke-test` opens the window and quits, for CI.
    let smoke = std::env::args().any(|a| a == "--smoke-test");
    // `soundcrate-desktop --check-text` checks that the window can draw text,
    // then quits. It exits with 1 when it can't, for CI.
    let check_text = std::env::args().any(|a| a == "--check-text");
    // Any folder given on the command line is added to the library.
    let folders: Vec<PathBuf> = std::env::args()
        .skip(1)
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .collect();
    gpui_platform::application()
        .with_assets(assets::Assets)
        .run(move |cx: &mut App| {
            motion::install(cx);
            if let Err(e) = fonts::load(cx) {
                eprintln!("could not load the app's typeface: {e:#}");
            }
            if check_text {
                match fonts::check(cx) {
                    Ok(()) => {
                        println!("text: ok");
                        std::process::exit(0);
                    }
                    Err(e) => {
                        eprintln!("text: {e}");
                        std::process::exit(1);
                    }
                }
            }
            bind_keys(cx);
            let bounds = Bounds::centered(None, size(px(1360.0), px(860.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                // On the Mac the app draws its own top bar under the window
                // buttons, and moves the window from it.
                titlebar: Some(TitlebarOptions {
                    title: Some("Soundcrate".into()),
                    appears_transparent: view::MAC,
                    traffic_light_position: view::MAC
                        .then(|| gpui::point(px(16.0), px(view::LIGHTS_Y))),
                }),
                app_owns_titlebar_drag: view::MAC,
                window_min_size: Some(size(px(900.0), px(560.0))),
                app_id: Some("soundcrate".into()),
                ..Default::default()
            };
            cx.open_window(options, move |window, cx| {
                cx.new(|cx| {
                    let mut browser = Browser::new(window, cx);
                    for folder in &folders {
                        browser.add_root(folder, cx);
                    }
                    browser
                })
            })
            .detach();
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
            if smoke {
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(Duration::from_secs(8)).await;
                    cx.update(|cx| cx.quit());
                })
                .detach();
            }
        });
}

#[cfg(test)]
mod mini_wave_tests {
    use super::*;

    #[test]
    fn picking_several_samples() {
        let ids = [10, 11, 12, 13, 14];
        // Shift from the selected row (1) to row 3.
        assert_eq!(pick_rows(&ids, &[], Some(1), 3, true, false), [11, 12, 13]);
        // Cmd adds to the selected one, then takes one out again.
        let two = pick_rows(&ids, &[], Some(0), 2, false, true);
        assert_eq!(two, [10, 12]);
        assert_eq!(pick_rows(&ids, &two, Some(2), 0, false, true), [12]);
        // A plain press on a picked row keeps them; elsewhere starts over.
        assert_eq!(pick_rows(&ids, &two, Some(2), 0, false, false), [10, 12]);
        assert!(pick_rows(&ids, &two, Some(2), 4, false, false).is_empty());
    }

    #[test]
    fn a_cut_moves_the_playhead_only_inside_it() {
        assert_eq!(place_in_section(0.5, None), 0.5);
        // Half way through the cut from 40% to 60% is the middle of the file.
        assert!((place_in_section(0.5, Some((0.4, 0.6))) - 0.5).abs() < 1e-6);
        assert!((place_in_section(0.0, Some((0.4, 0.6))) - 0.4).abs() < 1e-6);
    }

    #[test]
    fn empty_and_short_waveforms_render_without_panic() {
        assert!(mini_wave_peaks(&[]).is_empty());
        assert_eq!(mini_wave_peaks(&[(-0.75, 0.25)]), vec![0.75; 64]);
    }

    #[test]
    fn waveform_bars_keep_the_peak_magnitude() {
        let mut peaks = vec![(0.0, 0.0); 128];
        peaks[80] = (-0.9, 0.2);
        assert_eq!(mini_wave_peaks(&peaks)[40], 0.9);
    }
}

#[cfg(test)]
mod prepared_tests {
    use super::*;

    #[test]
    fn prepared_versions_never_share_a_file() {
        let data = Path::new("/data");
        let a = Path::new("/lib/Pack A/Kick 01.wav");
        let b = Path::new("/lib/Pack B/Kick 01.wav");
        let key = Some((2.0, 1.0));
        let first = prepared_path(data, (1, a, "Kick 01"), Some("Am".into()), key, None);
        // Same name in another pack, same project key.
        let other = prepared_path(data, (2, b, "Kick 01"), Some("Am".into()), key, None);
        assert_ne!(first, other);
        // Two different cuts of one loop.
        let cut1 = prepared_path(data, (1, a, "Kick 01"), None, None, Some((0.0, 0.5)));
        let cut2 = prepared_path(data, (1, a, "Kick 01"), None, None, Some((0.5, 1.0)));
        assert_ne!(cut1, cut2);
        // The same version keeps its file, and it lives with the app's data,
        // not in a temporary folder the system empties.
        assert_eq!(
            first,
            prepared_path(data, (1, a, "Kick 01"), Some("Am".into()), key, None)
        );
        assert!(first.starts_with("/data/Prepared"));
        let name = first.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with("Kick 01 (Am) "), "{name}");
        assert!(name.ends_with(".wav"));
    }
}
