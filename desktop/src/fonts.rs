//! The app's typeface, built into the program so every system draws the same
//! letters. It's IBM Plex Sans under the SIL Open Font License, renamed to
//! Soundcrate Sans as that license asks of changed copies (see
//! `assets/fonts/README.md`).

use std::borrow::Cow;

use gpui::{App, font, px};

/// The family name the window asks for.
pub const UI_FONT: &str = "Soundcrate Sans";

/// Adds the built-in typeface to the app's text system.
pub fn load(cx: &App) -> anyhow::Result<()> {
    cx.text_system().add_fonts(vec![
        Cow::Borrowed(include_bytes!("../../assets/fonts/SoundcrateSans-Regular.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../assets/fonts/SoundcrateSans-SemiBold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../assets/fonts/SoundcrateSans-Bold.ttf").as_slice()),
    ])
}

/// Checks that the window will really draw text.
///
/// GPUI falls back to a text system that lays words out but draws nothing
/// when the build leaves out the system's text support (on a Mac, the
/// `font-kit` feature). That fallback gives every letter the same width, so a
/// narrow `i` as wide as a `W` means no text would show.
pub fn check(cx: &App) -> Result<(), String> {
    let text = cx.text_system();
    let id = text.resolve_font(&font(UI_FONT));
    let family = text.get_font_for_id(id).map(|f| f.family.to_string());
    if family.as_deref() != Some(UI_FONT) {
        return Err(format!(
            "the {UI_FONT} typeface didn't load (got {family:?})"
        ));
    }
    let width = |c| {
        text.advance(id, px(14.0), c)
            .map(|s| f32::from(s.width))
            .map_err(|e| format!("no width for '{c}': {e}"))
    };
    let (narrow, wide) = (width('i')?, width('W')?);
    if narrow >= wide {
        return Err(format!(
            "'i' is as wide as 'W' ({narrow} and {wide}), so the build has no real text system"
        ));
    }
    Ok(())
}
