//! The menu bar on macOS: About, Settings and Quit under the app's name,
//! then File, View and Play. Other systems have no menu bar; the same
//! things are in the app's side bar and settings.

use gpui::{App, Menu, MenuItem};

use crate::i18n::{Lang, reveal_text, t};
use crate::{
    About, AddFolder, CheckUpdates, CopyPath, Down, FindSimilar, Hide, HideOthers, LangEn, LangEs,
    LangPt, NewCollection, OpenSettings, PlayPause, Quit, RevealSample, ShowAll, ShowFavorites,
    ShowPacks, ShowSounds, ThemeDark, ThemeLight, ThemePref, ThemeSystem, Up, VolumeDown, VolumeUp,
};

/// Sets the menu bar in the chosen language, with the theme and language
/// ticked.
pub fn set(cx: &App, lang: Lang, theme: ThemePref) {
    if !cfg!(target_os = "macos") {
        return;
    }
    cx.set_menus(menus(lang, theme));
}

fn menus(lang: Lang, theme: ThemePref) -> Vec<Menu> {
    vec![
        Menu::new("Soundcrate").items([
            MenuItem::action(t(lang, "menu_about"), About),
            MenuItem::action(t(lang, "menu_updates"), CheckUpdates),
            MenuItem::separator(),
            MenuItem::action(t(lang, "menu_settings"), OpenSettings),
            MenuItem::separator(),
            MenuItem::action(t(lang, "menu_hide"), Hide),
            MenuItem::action(t(lang, "menu_hide_others"), HideOthers),
            MenuItem::action(t(lang, "menu_show_all"), ShowAll),
            MenuItem::separator(),
            MenuItem::action(t(lang, "menu_quit"), Quit),
        ]),
        Menu::new(t(lang, "menu_file")).items([
            MenuItem::action(t(lang, "menu_add_folder"), AddFolder),
            MenuItem::action(t(lang, "menu_new_collection"), NewCollection),
            MenuItem::separator(),
            MenuItem::action(reveal_text(lang), RevealSample),
            MenuItem::action(t(lang, "copy_path"), CopyPath),
        ]),
        Menu::new(t(lang, "menu_view")).items([
            MenuItem::action(t(lang, "sounds"), ShowSounds),
            MenuItem::action(t(lang, "packs"), ShowPacks),
            MenuItem::action(t(lang, "favorites"), ShowFavorites),
            MenuItem::separator(),
            MenuItem::submenu(
                Menu::new(t(lang, "theme")).items([
                    MenuItem::action(t(lang, "theme_system"), ThemeSystem)
                        .checked(theme == ThemePref::System),
                    MenuItem::action(t(lang, "theme_light"), ThemeLight)
                        .checked(theme == ThemePref::Light),
                    MenuItem::action(t(lang, "theme_dark"), ThemeDark)
                        .checked(theme == ThemePref::Dark),
                ]),
            ),
            MenuItem::submenu(Menu::new(t(lang, "language")).items([
                MenuItem::action(Lang::Pt.native_name(), LangPt).checked(lang == Lang::Pt),
                MenuItem::action(Lang::En.native_name(), LangEn).checked(lang == Lang::En),
                MenuItem::action(Lang::Es.native_name(), LangEs).checked(lang == Lang::Es),
            ])),
        ]),
        Menu::new(t(lang, "menu_play")).items([
            MenuItem::action(t(lang, "menu_play_pause"), PlayPause),
            MenuItem::action(t(lang, "menu_next"), Down),
            MenuItem::action(t(lang, "menu_previous"), Up),
            MenuItem::separator(),
            MenuItem::action(t(lang, "menu_volume_up"), VolumeUp),
            MenuItem::action(t(lang, "menu_volume_down"), VolumeDown),
            MenuItem::separator(),
            MenuItem::action(t(lang, "similar"), FindSimilar),
        ]),
    ]
}
