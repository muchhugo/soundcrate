//! The app's colours: solid black and white, in a dark and a light version.
//! Flat colours only, no gradients. Each colour is a function, because the
//! theme can change while the app runs.
#![allow(non_snake_case)]

use std::sync::atomic::{AtomicBool, Ordering};

static DARK: AtomicBool = AtomicBool::new(true);

/// Picks the dark or the light colours for everything drawn from now on.
pub fn set_dark(dark: bool) {
    DARK.store(dark, Ordering::Relaxed);
}

pub fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

macro_rules! colour {
    ($(#[$doc:meta])* $name:ident, $dark:expr, $light:expr) => {
        $(#[$doc])*
        pub fn $name() -> u32 {
            if is_dark() { $dark } else { $light }
        }
    };
}

colour!(
    /// Window background, side bar, top bar and player.
    BG,
    0x0f0f0f,
    0xffffff
);
colour!(PANEL, 0x0f0f0f, 0xffffff);
colour!(
    /// Search box, inputs and menus.
    FIELD,
    0x1a1a1a,
    0xf4f4f4
);
colour!(BORDER, 0x262626, 0xe6e6e6);
colour!(ROW_HOVER, 0x1a1a1a, 0xf4f4f4);
colour!(ROW_SELECTED, 0x232323, 0xe9e9e9);
colour!(BUTTON, 0x1a1a1a, 0xf4f4f4);
colour!(BUTTON_HOVER, 0x262626, 0xe6e6e6);

colour!(
    /// Main text.
    TEXT,
    0xededed,
    0x111111
);
colour!(DIM, 0x9a9a9a, 0x5e5e5e);
colour!(FAINT, 0x6a6a6a, 0x8f8f8f);

colour!(
    /// The accent is the text colour itself: chosen things are inverted.
    ACCENT,
    0xededed,
    0x111111
);
colour!(ACCENT_HOVER, 0xffffff, 0x000000);
colour!(
    /// Text on the accent.
    ON_ACCENT,
    0x0f0f0f,
    0xffffff
);
colour!(
    /// The chosen side bar item.
    ACCENT_SOFT,
    0x1e1e1eff,
    0xf0f0f0ff
);
colour!(
    /// The kept section of the waveform (with alpha).
    SECTION,
    0xededed26,
    0x1111111f
);
colour!(
    /// Selected text (with alpha).
    SELECTION,
    0xededed4d,
    0x11111133
);

colour!(
    /// Labels the AI suggested.
    AI,
    0x9a9a9a,
    0x5e5e5e
);
colour!(AI_SOFT, 0xededed14, 0x1111110f);
colour!(
    /// Labels the user set.
    USER,
    0xededed,
    0x111111
);

colour!(
    /// The waveform before and after the play head.
    WAVE,
    0x4a4a4a,
    0xc2c2c2
);
colour!(WAVE_PLAYED, 0xededed, 0x111111);
colour!(PLAYHEAD, 0xededed, 0x111111);

colour!(
    /// Dims the app behind a dialog (with alpha).
    OVERLAY,
    0x000000a6,
    0x00000059
);

/// Grey covers for packs without one, with the text colour on each.
pub fn COVERS() -> [(u32, u32); 6] {
    if is_dark() {
        [
            (0x2a2a2a, 0xededed),
            (0x333333, 0xededed),
            (0x242424, 0xededed),
            (0x3b3b3b, 0xededed),
            (0x2e2e2e, 0xededed),
            (0x444444, 0xededed),
        ]
    } else {
        [
            (0xe4e4e4, 0x111111),
            (0xdadada, 0x111111),
            (0xececec, 0x111111),
            (0xd2d2d2, 0x111111),
            (0xe0e0e0, 0x111111),
            (0xcacaca, 0x111111),
        ]
    }
}
