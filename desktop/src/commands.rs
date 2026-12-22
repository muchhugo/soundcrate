//! What the menus, the "more" menu of a row and the new settings do.

use gpui::{ClipboardItem, Context, Window};

use crate::i18n::Lang;
use crate::{
    About, AddFolder, Browser, CheckUpdates, CopyPath, FilterMenu, LangEn, LangEs, LangPt,
    NewCollection, OpenSettings, Place, RevealSample, Section, ShowFavorites, ShowPacks,
    ShowSounds, ThemeDark, ThemeLight, ThemePref, ThemeSystem, VolumeDown, VolumeUp, menus,
};

/// The project's page, where its releases are.
pub const REPO: &str = "https://github.com/muchhugo/soundcrate";

/// How much one press of the volume keys changes the volume.
const VOLUME_STEP: f32 = 0.1;

impl Browser {
    /// Notes that a menu closed because of a click outside it, so the click
    /// on its own button doesn't open it again at once.
    pub fn closed_now(&mut self, menu: &'static str) {
        self.closed_menu = Some((menu, std::time::Instant::now()));
    }

    /// Whether this menu closed a moment ago, by the same click.
    pub fn just_closed(&mut self, menu: &'static str) -> bool {
        match self.closed_menu.take() {
            Some((m, at)) => m == menu && at.elapsed() < std::time::Duration::from_millis(300),
            None => false,
        }
    }

    pub fn set_theme(&mut self, theme: ThemePref, cx: &mut Context<Self>) {
        self.theme = theme;
        let _ = self.lib.set_setting("theme", theme.code());
        menus::set(cx, self.lang, theme);
        cx.notify();
    }

    pub fn set_compact(&mut self, compact: bool, cx: &mut Context<Self>) {
        self.compact = compact;
        let _ = self
            .lib
            .set_setting("compact", if compact { "1" } else { "0" });
        cx.notify();
    }

    pub fn set_autoplay(&mut self, on: bool, cx: &mut Context<Self>) {
        self.autoplay = on;
        let _ = self.lib.set_setting("autoplay", if on { "1" } else { "0" });
        cx.notify();
    }

    pub fn set_analysis_fast(&mut self, fast: bool, cx: &mut Context<Self>) {
        self.analysis_fast = fast;
        let _ = self
            .lib
            .set_setting("analysis_fast", if fast { "1" } else { "0" });
        if let Some(e) = &self.engine {
            e.set_fast(fast);
        }
        cx.notify();
    }

    pub fn set_battery_pause(&mut self, on: bool, cx: &mut Context<Self>) {
        self.battery_pause = on;
        let _ = self
            .lib
            .set_setting("battery_pause", if on { "1" } else { "0" });
        if let Some(e) = &self.engine {
            e.set_battery_pause(on);
        }
        cx.notify();
    }

    /// Opens or closes a filter's menu under its button.
    pub fn toggle_filter_menu(&mut self, which: FilterMenu, cx: &mut Context<Self>) {
        self.filter_menu = (self.filter_menu != Some(which)).then_some(which);
        self.sort_menu = false;
        cx.notify();
    }

    /// Opens or closes the "more" menu of a row.
    pub fn toggle_row_menu(&mut self, id: i64, cx: &mut Context<Self>) {
        self.row_menu = (self.row_menu != Some(id)).then_some(id);
        self.correcting = None;
        cx.notify();
    }

    pub fn close_row_menu(&mut self, cx: &mut Context<Self>) {
        self.row_menu = None;
        self.correcting = None;
        cx.notify();
    }

    /// Opens the page of the pack a sample is in, or its library folder when
    /// it sits loose in it.
    pub fn open_pack_of(&mut self, root: i64, pack_dir: &str, cx: &mut Context<Self>) {
        self.row_menu = None;
        if pack_dir.is_empty() {
            self.set_place(Place::Root(root), cx);
        } else {
            self.open_pack(root, pack_dir, cx);
        }
    }

    /// The file of a sample shown in the list or the player.
    fn path_of(&self, id: i64) -> Option<std::path::PathBuf> {
        self.rows
            .iter()
            .chain(self.player_row.as_ref())
            .find(|r| r.id == id)
            .map(|r| r.path.clone())
    }

    pub fn reveal(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(path) = self.path_of(id) {
            cx.reveal_path(&path);
        }
        self.close_row_menu(cx);
    }

    pub fn copy_path(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(path) = self.path_of(id) {
            cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()));
        }
        self.close_row_menu(cx);
    }

    /// Measures what the app keeps on disk: its data (the library, waveforms
    /// and covers) and the AI model.
    pub fn measure_disk(&mut self, cx: &mut Context<Self>) {
        let data = self.db_path.parent().map(|p| p.to_path_buf());
        let models = self.models_dir();
        let task = cx.background_executor().spawn(async move {
            let models_size = dir_size(&models);
            let data_size = data.as_deref().map_or(0, dir_size).saturating_sub(
                if data.as_deref().is_some_and(|d| models.starts_with(d)) {
                    models_size
                } else {
                    0
                },
            );
            (data_size, models_size)
        });
        cx.spawn(async move |this, cx| {
            let sizes = task.await;
            let _ = this.update(cx, |this, cx| {
                this.disk = Some(sizes);
                cx.notify();
            });
        })
        .detach();
    }

    // ---- menu actions -------------------------------------------------------

    pub(crate) fn about_action(&mut self, _: &About, _: &mut Window, cx: &mut Context<Self>) {
        self.open_settings(Section::About, cx);
    }

    pub(crate) fn settings_action(
        &mut self,
        _: &OpenSettings,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_settings(Section::General, cx);
    }

    pub(crate) fn updates_action(
        &mut self,
        _: &CheckUpdates,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.open_url(&format!("{REPO}/releases/latest"));
    }

    pub(crate) fn add_folder_action(
        &mut self,
        _: &AddFolder,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.add_folder(cx);
    }

    pub(crate) fn new_collection_action(
        &mut self,
        _: &NewCollection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings = None;
        self.start_new_collection(window, cx);
    }

    pub(crate) fn reveal_action(
        &mut self,
        _: &RevealSample,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.selected {
            self.reveal(id, cx);
        }
    }

    pub(crate) fn copy_path_action(
        &mut self,
        _: &CopyPath,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.selected {
            self.copy_path(id, cx);
        }
    }

    pub(crate) fn sounds_action(&mut self, _: &ShowSounds, _: &mut Window, cx: &mut Context<Self>) {
        self.settings = None;
        self.set_place(Place::All, cx);
    }

    pub(crate) fn packs_action(&mut self, _: &ShowPacks, _: &mut Window, cx: &mut Context<Self>) {
        self.settings = None;
        self.set_place(Place::Packs, cx);
    }

    pub(crate) fn favorites_action(
        &mut self,
        _: &ShowFavorites,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings = None;
        self.set_place(Place::Favorites, cx);
    }

    pub(crate) fn theme_system(&mut self, _: &ThemeSystem, _: &mut Window, cx: &mut Context<Self>) {
        self.set_theme(ThemePref::System, cx);
    }

    pub(crate) fn theme_light(&mut self, _: &ThemeLight, _: &mut Window, cx: &mut Context<Self>) {
        self.set_theme(ThemePref::Light, cx);
    }

    pub(crate) fn theme_dark(&mut self, _: &ThemeDark, _: &mut Window, cx: &mut Context<Self>) {
        self.set_theme(ThemePref::Dark, cx);
    }

    pub(crate) fn lang_pt(&mut self, _: &LangPt, _: &mut Window, cx: &mut Context<Self>) {
        self.set_lang(Lang::Pt, cx);
    }

    pub(crate) fn lang_en(&mut self, _: &LangEn, _: &mut Window, cx: &mut Context<Self>) {
        self.set_lang(Lang::En, cx);
    }

    pub(crate) fn lang_es(&mut self, _: &LangEs, _: &mut Window, cx: &mut Context<Self>) {
        self.set_lang(Lang::Es, cx);
    }

    pub(crate) fn volume_up(&mut self, _: &VolumeUp, _: &mut Window, cx: &mut Context<Self>) {
        let v = self.player.volume() + VOLUME_STEP;
        self.set_volume(v.min(1.0), cx);
    }

    pub(crate) fn volume_down(&mut self, _: &VolumeDown, _: &mut Window, cx: &mut Context<Self>) {
        let v = self.player.volume() - VOLUME_STEP;
        self.set_volume(v.max(0.0), cx);
    }
}

/// The bytes the files under a folder take.
fn dir_size(dir: &std::path::Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(_) => e.metadata().map_or(0, |m| m.len()),
            Err(_) => 0,
        })
        .sum()
}
