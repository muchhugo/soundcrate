//! The app's colours, taken from the logo: warm ink, paper, crate wood and
//! the green of the record labels. Flat colours only, no gradients.

/// Window background (the logo's ink).
pub const BG: u32 = 0x1c1a17;
/// Side bar, top bar and other panels.
pub const PANEL: u32 = 0x23201c;
/// Search box, inputs and the waveform's well.
pub const FIELD: u32 = 0x141210;
pub const BORDER: u32 = 0x34302a;
pub const ROW_HOVER: u32 = 0x2a2622;
/// The selected row, tinted with crate wood.
pub const ROW_SELECTED: u32 = 0x3a2c1f;
pub const BUTTON: u32 = 0x2c2823;
pub const BUTTON_HOVER: u32 = 0x36312b;

/// Main text (the logo's paper).
pub const TEXT: u32 = 0xf2e9da;
pub const DIM: u32 = 0xaea392;
pub const FAINT: u32 = 0x766d60;

/// The accent (the crate's front board).
pub const ACCENT: u32 = 0xe0822f;
pub const ACCENT_HOVER: u32 = 0xf19d4c;
/// Text on the accent.
pub const ON_ACCENT: u32 = 0x1c1a17;
/// The accent with alpha, for the chosen side bar item.
pub const ACCENT_SOFT: u32 = 0xe0822f38;
/// The accent with alpha, for the kept section of the waveform.
pub const SECTION: u32 = 0xe0822f40;
/// The accent with alpha, for selected text.
pub const SELECTION: u32 = 0xe0822f66;

/// Labels the AI suggested (the green of the record labels).
pub const AI: u32 = 0x8fd43a;
pub const AI_SOFT: u32 = 0x8fd43a22;
/// Labels the user set (the crate's light wood).
pub const USER: u32 = 0xf7c27e;

/// The waveform before and after the play head.
pub const WAVE: u32 = 0x6e665a;
pub const WAVE_PLAYED: u32 = 0xf7c27e;
pub const PLAYHEAD: u32 = 0xf2e9da;

/// Dims the app behind a dialog.
pub const OVERLAY: u32 = 0x00000099;

/// Flat colours for packs without a cover, with the text colour on each.
pub const COVERS: [(u32, u32); 6] = [
    (0xa8542a, 0xf2e9da),
    (0x6b7a35, 0xf2e9da),
    (0xc99a2e, 0x1c1a17),
    (0x8a5a44, 0xf2e9da),
    (0x4f6b3a, 0xf2e9da),
    (0xd9cbb3, 0x1c1a17),
];
