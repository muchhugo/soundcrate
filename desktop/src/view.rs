//! How the browser looks: the side bar, the pages (sounds, packs, one pack),
//! the filter panel, the player at the bottom, the status line and settings.

use std::cell::Cell;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use gpui::{
    Anchor, Animation, AnimationExt, AnyElement, Bounds, ClickEvent, Context, Div, ElementId,
    Entity, ExternalPaths, FontWeight, Image, ImageFormat, MouseButton, MouseDownEvent,
    MouseMoveEvent, Pixels, Point, Render, SharedString, Stateful, Svg, Window, anchored, canvas,
    deferred, div, fill, img, point, prelude::*, px, rgb, rgba, size, svg, uniform_list,
};

/// The app icon, small, for the side bar.
static LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../../assets/icons/soundcrate-64.png").to_vec(),
    ))
});

use soundcrate_core::db::{Row, Sort, Source};
use soundcrate_core::tags::Kind;

use crate::covers;
use crate::engine::{ModelState, TextModel};
use crate::fonts::UI_FONT;
use crate::i18n::{Lang, label, num, reveal_text, t};
use crate::text_input::TextInput;
use crate::theme::*;
use crate::{Browser, FilterMenu, Mode, Place, Section, ThemePref, flats, key_label, note_label};
use gpui::WindowAppearance;

/// The app draws its own top bar under the Mac window buttons.
pub const MAC: bool = cfg!(target_os = "macos");
/// Height of the window's top bar.
const BAR_H: f32 = 48.0;
/// How far down the Mac window buttons sit, to centre them in the bar.
pub const LIGHTS_Y: f32 = 17.0;
/// Room the Mac window buttons take at the bar's left, with the gap after.
const LIGHTS_W: f32 = 86.0;
/// Where the side bar's words start, so headings and items line up.
const SIDE_X: f32 = 18.0;

thread_local! {
    /// Where the last press on a button or field landed. The top bar moves
    /// the window only for a press on its empty part.
    static CONTROL_PRESS: Cell<Option<Point<Pixels>>> = const { Cell::new(None) };
}

/// Marks `e` as a control, so a press on it doesn't move the window.
fn control<E: InteractiveElement>(e: E) -> E {
    e.on_mouse_down(MouseButton::Left, |ev: &MouseDownEvent, _, _| {
        CONTROL_PRESS.set(Some(ev.position))
    })
}

/// Height of a row in the sample list, normal and compact.
const ROW_H: f32 = 48.0;
const ROW_H_COMPACT: f32 = 36.0;
/// Width of the short waveform in each row.
const MINI_WAVE_W: f32 = 150.0;

fn row_cover_side(compact: bool) -> f32 {
    if compact { 26.0 } else { 36.0 }
}
/// Below this window width the filters open over the list.
const NARROW_W: f32 = 1180.0;
/// Space between the window's edge and the page.
const PAGE_X: f32 = 24.0;
/// Width of a pack's cover card, with the gap after it.
const PACK_CARD_W: f32 = 192.0;
/// Space between two pack cards in a line.
const PACK_GAP: f32 = 16.0;

/// The width of each card when `cols` of them share `room`, with the gaps.
fn pack_card_width(room: f32, cols: usize) -> f32 {
    let cols = cols.max(1) as f32;
    ((room - PACK_GAP * (cols - 1.0)) / cols).max(PACK_CARD_W - PACK_GAP)
}

/// BPM ranges the filter panel offers as shortcuts.
const BPMS: [(f32, f32); 4] = [(60.0, 90.0), (90.0, 110.0), (110.0, 130.0), (130.0, 150.0)];

/// Names for the filter menus, to tell which one closed a moment ago.
const FILTER_MENU_IDS: [&str; 5] = ["f-inst", "f-genre", "f-key", "f-bpm", "f-kind"];

/// The orders in the sort menu, with their element ids.
const SORTS: [(Sort, &str); 8] = [
    (Sort::Folder, "s-folder"),
    (Sort::Name, "s-name"),
    (Sort::Bpm, "s-bpm"),
    (Sort::Key, "s-key"),
    (Sort::Duration, "s-len"),
    (Sort::Kind, "s-kind"),
    (Sort::Recent, "s-new"),
    (Sort::Random, "s-random"),
];

fn sort_name(lang: Lang, sort: Sort) -> &'static str {
    match sort {
        Sort::Folder => t(lang, "sort_folder"),
        Sort::Name => t(lang, "sort_name"),
        Sort::Bpm => t(lang, "sort_bpm"),
        Sort::Key => t(lang, "sort_key"),
        Sort::Duration => t(lang, "sort_duration"),
        Sort::Kind => t(lang, "sort_kind"),
        Sort::Recent => t(lang, "sort_recent"),
        Sort::Random => t(lang, "sort_random"),
    }
}

fn icon(name: &'static str, side: f32, color: u32) -> Svg {
    svg()
        .path(format!("ui/{name}.svg"))
        .size(px(side))
        .flex_none()
        .text_color(rgb(color))
}

/// "1 sample", "3 samples": the word follows the number.
fn count(lang: Lang, n: i64, one: &str, many: &str) -> String {
    let word = t(lang, if n == 1 { one } else { many });
    format!("{n} {}", word.to_lowercase())
}

/// A rounded button for a value, filled when it is chosen.
fn chip(id: impl Into<ElementId>, text: impl Into<SharedString>, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .h(px(26.0))
        .px(px(10.0))
        .rounded(px(13.0))
        .border_1()
        .text_xs()
        .cursor_pointer()
        .when(on, |d| {
            d.bg(rgb(ACCENT()))
                .border_color(rgb(ACCENT()))
                .text_color(rgb(ON_ACCENT()))
        })
        .when(!on, |d| {
            d.border_color(rgb(BORDER()))
                .text_color(rgb(TEXT()))
                .hover(|s| s.border_color(rgb(DIM())))
        })
        .child(text.into())
}

fn base_button(id: impl Into<ElementId>) -> Stateful<Div> {
    control(div().id(id))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.0))
        .px(px(12.0))
        .h(px(30.0))
        .rounded(px(15.0))
        .text_xs()
        .cursor_pointer()
}

fn button(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    base_button(id)
        .border_1()
        .border_color(rgb(BORDER()))
        .text_color(rgb(TEXT()))
        .hover(|s| s.border_color(rgb(DIM())))
        .child(text.into())
}

fn primary(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    base_button(id)
        .bg(rgb(ACCENT()))
        .text_color(rgb(ON_ACCENT()))
        .hover(|s| s.bg(rgb(ACCENT_HOVER())))
        .child(text.into())
}

/// A button with an icon before its words, filled when `on`.
fn icon_text_button(
    id: impl Into<ElementId>,
    name: &'static str,
    text: impl Into<SharedString>,
    on: bool,
) -> Stateful<Div> {
    base_button(id)
        .border_1()
        .when(on, |d| {
            d.bg(rgb(ACCENT()))
                .border_color(rgb(ACCENT()))
                .text_color(rgb(ON_ACCENT()))
        })
        .when(!on, |d| {
            d.border_color(rgb(BORDER()))
                .text_color(rgb(TEXT()))
                .hover(|s| s.border_color(rgb(DIM())))
        })
        .child(icon(name, 13.0, if on { ON_ACCENT() } else { TEXT() }))
        .child(text.into())
}

fn icon_button(id: impl Into<ElementId>, name: &'static str, color: u32) -> Stateful<Div> {
    control(div().id(id))
        .flex_none()
        .size(px(28.0))
        .rounded(px(14.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(BUTTON())))
        .child(icon(name, 15.0, color))
}

fn heading(text: &'static str) -> Div {
    div()
        .px(px(SIDE_X))
        .pt_4()
        .pb_1()
        .text_size(px(11.0))
        .text_color(rgb(DIM()))
        .child(text)
}

/// A side bar heading with a small + at its end.
fn heading_with_add(text: &'static str, id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .group(id)
        .flex()
        .items_center()
        .pl(px(SIDE_X))
        .pr(px(14.0))
        .pt_4()
        .pb_1()
        .cursor_pointer()
        .child(
            div()
                .flex_1()
                .text_size(px(11.0))
                .text_color(rgb(DIM()))
                .child(text),
        )
        .child(
            div()
                .size(px(18.0))
                .rounded(px(9.0))
                .flex()
                .items_center()
                .justify_center()
                .group_hover(id, |s| s.bg(rgb(BUTTON())))
                .child(icon("plus", 11.0, DIM())),
        )
}

fn side_item(
    id: impl Into<ElementId>,
    glyph: &'static str,
    text: impl Into<SharedString>,
    count: Option<String>,
    on: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .mx_2()
        .px(px(10.0))
        .h(px(30.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .gap_2()
        .cursor_pointer()
        .when(on, |d| {
            d.bg(rgba(ACCENT_SOFT()))
                .text_color(rgb(TEXT()))
                .font_weight(FontWeight::MEDIUM)
        })
        .when(!on, |d| {
            d.text_color(rgb(DIM()))
                .hover(|s| s.bg(rgb(ROW_HOVER())).text_color(rgb(TEXT())))
        })
        .child(icon(glyph, 15.0, if on { TEXT() } else { DIM() }))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(text.into()),
        )
        .when_some(count, |d, c| {
            d.child(div().text_size(px(11.0)).text_color(rgb(DIM())).child(c))
        })
}

/// One part of a row of buttons where one is chosen.
fn segment(id: impl Into<ElementId>, text: impl Into<SharedString>, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex_1()
        .h(px(28.0))
        .px(px(12.0))
        .flex()
        .items_center()
        .justify_center()
        .whitespace_nowrap()
        .text_xs()
        .cursor_pointer()
        .when(on, |d| d.bg(rgb(ACCENT())).text_color(rgb(ON_ACCENT())))
        .when(!on, |d| {
            d.bg(rgb(BG()))
                .text_color(rgb(DIM()))
                .hover(|s| s.text_color(rgb(TEXT())))
        })
        .child(text.into())
}

/// A tab with a count under its name, for the type filter.
fn count_tab(id: &'static str, text: &'static str, n: Option<String>, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex_1()
        .min_w_0()
        .py(px(5.0))
        .flex()
        .flex_col()
        .items_center()
        .text_xs()
        .cursor_pointer()
        .when(on, |d| d.bg(rgb(ACCENT())).text_color(rgb(ON_ACCENT())))
        .when(!on, |d| {
            d.bg(rgb(BG()))
                .text_color(rgb(DIM()))
                .hover(|s| s.text_color(rgb(TEXT())))
        })
        .child(div().whitespace_nowrap().child(text))
        .when_some(n, |d, n| {
            d.child(
                div()
                    .whitespace_nowrap()
                    .text_size(px(11.0))
                    .opacity(0.7)
                    .child(n),
            )
        })
}

/// The frame for segments: thin lines between them, from the frame's own
/// colour showing through the gaps.
fn segments() -> Div {
    div()
        .flex()
        .gap(px(1.0))
        .rounded(px(6.0))
        .overflow_hidden()
        .border_1()
        .border_color(rgb(BORDER()))
        .bg(rgb(BORDER()))
}

/// A switch for a yes or no setting.
fn switch(id: &'static str, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .w(px(34.0))
        .h(px(20.0))
        .rounded(px(10.0))
        .p(px(2.0))
        .flex()
        .cursor_pointer()
        .bg(rgb(if on { ACCENT() } else { BORDER() }))
        .when(on, |d| d.justify_end())
        .child(div().size(px(16.0)).rounded(px(8.0)).bg(rgb(BG())))
}

/// A line with a small box that is ticked when `on`, for a yes or no setting.
fn toggle_row(id: &'static str, text: &'static str, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_2()
        .pt_1()
        .text_xs()
        .cursor_pointer()
        .text_color(rgb(if on { TEXT() } else { DIM() }))
        .hover(|s| s.text_color(rgb(TEXT())))
        .child(
            div()
                .flex_none()
                .size(px(16.0))
                .rounded(px(3.0))
                .border_1()
                .flex()
                .items_center()
                .justify_center()
                .when(on, |d| {
                    d.bg(rgb(ACCENT())).border_color(rgb(ACCENT())).child(icon(
                        "check",
                        11.0,
                        ON_ACCENT(),
                    ))
                })
                .when(!on, |d| d.border_color(rgb(FAINT()))),
        )
        .child(text)
}

fn section_name(lang: Lang, s: Section) -> &'static str {
    match s {
        Section::General => t(lang, "general"),
        Section::Library => t(lang, "library"),
        Section::Project => t(lang, "project"),
        Section::Model => t(lang, "ai_model"),
        Section::Shortcuts => t(lang, "shortcuts_title"),
        Section::About => t(lang, "about"),
    }
}

/// A setting: its name and a line on what it does on the left, its control
/// on the right.
fn setting_block(title: &'static str, hint: &'static str, body: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap_6()
        .py(px(14.0))
        .border_b_1()
        .border_color(rgb(BORDER()))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(div().text_sm().child(title))
                .when(!hint.is_empty(), |d| {
                    d.child(div().text_xs().text_color(rgb(DIM())).child(hint))
                }),
        )
        .child(div().flex_none().child(body))
}

/// A setting whose control is wide, under its name instead of beside it.
fn setting_wide(title: &'static str, hint: &'static str, body: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .py(px(14.0))
        .border_b_1()
        .border_color(rgb(BORDER()))
        .child(div().text_sm().child(title))
        .when(!hint.is_empty(), |d| {
            d.child(div().text_xs().text_color(rgb(DIM())).child(hint))
        })
        .child(div().pt_1().child(body))
}

fn panel_title(text: &'static str) -> Div {
    div()
        .text_size(px(11.0))
        .text_color(rgb(DIM()))
        .pb(px(6.0))
        .child(text)
}

/// A size on disk, in the units people read.
fn size_text(lang: Lang, bytes: u64) -> String {
    let mb = bytes as f64 / 1_000_000.0;
    let text = if mb >= 1000.0 {
        format!("{:.1} GB", mb / 1000.0)
    } else if mb >= 10.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{mb:.1} MB")
    };
    if lang == Lang::En {
        text
    } else {
        text.replace('.', ",")
    }
}

/// A position in a sound as minutes and seconds.
/// A time in the player. Next to a sound shorter than ten seconds, whole
/// seconds say nothing ("0:00 to 0:00"), so tenths are shown instead.
fn clock(lang: Lang, secs: f32, total: f32) -> String {
    if total < 10.0 {
        return decimal(lang, format!("{:.1} s", secs.max(0.0)));
    }
    let s = secs.max(0.0).round() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

fn duration_text(lang: Lang, secs: Option<f32>) -> String {
    match secs {
        Some(s) if s >= 60.0 => format!("{}:{:02}", (s / 60.0) as u32, (s % 60.0) as u32),
        Some(s) if s >= 10.0 => format!("{s:.0} s"),
        Some(s) => decimal(lang, format!("{s:.1} s")),
        None => String::new(),
    }
}

/// Portuguese and Spanish write 5,6 where English writes 5.6.
fn decimal(lang: Lang, text: String) -> String {
    match lang {
        Lang::En => text,
        Lang::Pt | Lang::Es => text.replace('.', ","),
    }
}

fn bpm_text(lo: Option<f32>, hi: Option<f32>) -> String {
    match (lo, hi) {
        // One tempo, as the exact BPM filter sets it.
        (Some(a), Some(b)) if (b - a - 1.0).abs() < 0.01 => format!("{:.0} BPM", a + 0.5),
        (Some(a), Some(b)) => format!("{a:.0}–{b:.0} BPM"),
        (Some(a), None) => format!("{a:.0}+ BPM"),
        (None, Some(b)) => format!("≤ {b:.0} BPM"),
        (None, None) => String::new(),
    }
}

impl Browser {
    /// A pack's cover, or its initials on a flat colour when it has none.
    fn cover(&self, root: i64, pack_dir: &str, side: f32) -> AnyElement {
        if let Some(path) = self.cover_of(root, pack_dir) {
            return img(path.clone())
                .size(px(side))
                .flex_none()
                .rounded(px(3.0))
                .into_any_element();
        }
        let pack = match pack_dir.rsplit('/').next() {
            Some(last) if !last.is_empty() => last,
            _ => self
                .roots
                .iter()
                .find(|r| r.id == root)
                .map_or("", |r| r.name.as_str()),
        };
        let (bg, fg) = COVERS()[covers::color_index(pack, COVERS().len())];
        div()
            .size(px(side))
            .flex_none()
            .rounded(px(3.0))
            .bg(rgb(bg))
            .flex()
            .items_center()
            .justify_center()
            .text_color(rgb(fg))
            .font_weight(FontWeight::BOLD)
            .text_size(px((side * 0.32).max(10.0)))
            .child(covers::initials(pack))
            .into_any_element()
    }

    /// The bar across the top of the window. On the Mac it sits under the
    /// window buttons and moves the window when dragged by its empty part,
    /// and a double click zooms it, like any Mac title bar.
    fn window_bar(&self, id: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        let lights = MAC && !self.fullscreen;
        div()
            .id(id)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(BAR_H))
            .pl(px(if lights { LIGHTS_W } else { 16.0 }))
            .pr_4()
            .border_b_1()
            .border_color(rgb(BORDER()))
            .when(MAC, |d| {
                d.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, e: &MouseDownEvent, window, _| {
                        if CONTROL_PRESS.take() == Some(e.position) {
                            return;
                        }
                        if e.click_count == 2 {
                            this.window_drag = false;
                            window.titlebar_double_click();
                        } else {
                            this.window_drag = true;
                        }
                    }),
                )
                .on_mouse_move(cx.listener(
                    |this, _: &MouseMoveEvent, window, _| {
                        if std::mem::take(&mut this.window_drag) {
                            window.start_window_move();
                        }
                    },
                ))
            })
    }

    fn top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let search = control(
            div()
                .flex_1()
                .max_w(px(520.0))
                .h(px(34.0))
                .px_3()
                .rounded(px(8.0))
                .bg(rgb(FIELD()))
                .border_1()
                .border_color(if self.phrase_mode {
                    rgb(TEXT())
                } else {
                    rgb(BORDER())
                })
                .flex()
                .items_center()
                .gap_2()
                .child(icon(
                    if self.phrase_mode {
                        "sparkle"
                    } else {
                        "search"
                    },
                    14.0,
                    if self.phrase_mode { TEXT() } else { DIM() },
                ))
                .child(div().flex_1().min_w_0().child(self.search.clone()))
                .when(!self.narrow, |d| {
                    d.child(
                        div()
                            .flex_none()
                            .px_1()
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(rgb(BORDER()))
                            .text_xs()
                            .text_color(rgb(DIM()))
                            .child(if cfg!(target_os = "macos") {
                                "Cmd+F"
                            } else {
                                "Ctrl+F"
                            }),
                    )
                }),
        );
        self.window_bar("top-bar", cx)
            .child(
                icon_button(
                    "back",
                    "back",
                    if self.back.is_empty() {
                        FAINT()
                    } else {
                        TEXT()
                    },
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.go_back(cx))),
            )
            .child(
                icon_button(
                    "forward",
                    "forward",
                    if self.forward.is_empty() {
                        FAINT()
                    } else {
                        TEXT()
                    },
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.go_forward(cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .justify_center()
                    .px_4()
                    .child(search),
            )
            .child(
                icon_text_button("phrase", "sparkle", t(lang, "by_sound"), self.phrase_mode)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.toggle_phrase_mode(window, cx)
                    })),
            )
            .child(
                icon_text_button("match", "note", t(lang, "match_short"), self.match_project)
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_match_project(cx)),
                    ),
            )
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let place = &self.place;
        let browsing = self.settings.is_none();
        let in_packs = browsing && matches!(place, Place::Packs | Place::Pack { .. });
        let here = |p: Place| browsing && *place == p;
        let mut list = div()
            .id("sidebar-list")
            .flex_1()
            .overflow_y_scroll()
            .pb_3()
            .child(heading(t(lang, "library")))
            .child(
                side_item(
                    "all",
                    "sounds",
                    t(lang, "sounds"),
                    Some(num(lang, self.total_files())),
                    here(Place::All),
                )
                .on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| this.set_place(Place::All, cx)),
                ),
            )
            .child(
                side_item(
                    "packs",
                    "packs",
                    t(lang, "packs"),
                    Some(num(lang, self.packs.len() as i64)),
                    in_packs,
                )
                .on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| this.set_place(Place::Packs, cx)),
                ),
            )
            .child(
                side_item(
                    "favs",
                    "heart",
                    t(lang, "favorites"),
                    None,
                    here(Place::Favorites),
                )
                .on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| this.set_place(Place::Favorites, cx)),
                ),
            )
            .child(
                side_item(
                    "recent",
                    "clock",
                    t(lang, "recent"),
                    None,
                    here(Place::Recent),
                )
                .on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| this.set_place(Place::Recent, cx)),
                ),
            )
            .child(
                side_item(
                    "dups",
                    "duplicates",
                    t(lang, "duplicates"),
                    None,
                    here(Place::Duplicates),
                )
                .on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.set_place(Place::Duplicates, cx)
                    }),
                ),
            )
            .child(
                heading_with_add(t(lang, "collections"), "new-coll").on_click(cx.listener(
                    |this, _: &ClickEvent, window, cx| this.start_new_collection(window, cx),
                )),
            );
        for c in &self.collections {
            let id = c.id;
            list = list.child(
                side_item(
                    ("coll", id as u64),
                    "collection",
                    c.name.clone(),
                    Some(num(lang, c.files)),
                    here(Place::Collection(id)),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.set_place(Place::Collection(id), cx)
                })),
            );
        }
        if let Some(input) = &self.collection_input {
            list = list.child(
                div()
                    .mx_2()
                    .px_2()
                    .py_1()
                    .rounded(px(4.0))
                    .bg(rgb(FIELD()))
                    .border_1()
                    .border_color(rgb(ACCENT()))
                    .child(input.clone()),
            );
        } else if self.collections.is_empty() {
            list = list.child(
                div()
                    .px(px(SIDE_X))
                    .pr_4()
                    .py_1()
                    .text_xs()
                    .text_color(rgb(FAINT()))
                    .child(t(lang, "no_collections")),
            );
        }
        list = list.child(
            heading_with_add(t(lang, "folders"), "add-folder")
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.add_folder(cx))),
        );
        for r in &self.roots {
            let id = r.id;
            list = list.child(
                side_item(
                    ("root", id as u64),
                    "folder",
                    r.name.clone(),
                    Some(num(lang, r.files)),
                    here(Place::Root(id)),
                )
                .when(!r.online, |d| d.text_color(rgb(FAINT())))
                .child(
                    div()
                        .flex_none()
                        .size(px(6.0))
                        .rounded_full()
                        .bg(rgb(if r.online { AI() } else { FAINT() })),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.set_place(Place::Root(id), cx)
                })),
            );
        }
        let settings = self.settings;
        div()
            .w(px(224.0))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .bg(rgb(PANEL()))
            .border_r_1()
            .border_color(rgb(BORDER()))
            .text_sm()
            .child(
                div()
                    .flex_none()
                    .px(px(SIDE_X))
                    .pt(px(16.0))
                    .pb_1()
                    .flex()
                    .items_center()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(15.0))
                    .child("Soundcrate"),
            )
            .child(list)
            .children(self.progress_card(cx))
            .child(
                div()
                    .flex_none()
                    .py_2()
                    .border_t_1()
                    .border_color(rgb(BORDER()))
                    .child(
                        side_item(
                            "open-settings",
                            "settings",
                            t(lang, "settings"),
                            None,
                            settings.is_some_and(|s| s != Section::About),
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| this.open_settings(Section::General, cx),
                        )),
                    )
                    .child(
                        side_item(
                            "open-about",
                            "info",
                            t(lang, "about"),
                            None,
                            settings == Some(Section::About),
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| this.open_settings(Section::About, cx),
                        )),
                    ),
            )
    }

    /// How far the reading, analysis and listening have got, with exact
    /// counts, while there is work left.
    fn progress_card(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let lang = self.lang;
        let s = self.stats;
        let ai = self.model == ModelState::Ready;
        let reading = self.scanning.map(|(_, p)| p.found);
        let download = match (&self.model, &self.text_model) {
            (ModelState::Downloading(done, total), _) => Some(download_text(lang, *done, *total)),
            (_, Some(TextModel::Downloading(done, total))) => {
                Some(download_line(lang, "text_downloading", *done, *total))
            }
            _ => None,
        };
        let working = reading.is_some()
            || download.is_some()
            || (s.files > 0 && (s.analyzed < s.files || (ai && s.embedded < s.files)));
        let paused = self.paused();
        if !working && !paused {
            return None;
        }
        let on_battery = self.engine.as_ref().is_some_and(|e| e.waiting_for_power());
        let line = |title: &'static str, done: i64, total: i64| {
            let frac = if total > 0 {
                (done as f32 / total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .text_xs()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_color(rgb(DIM()))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(title),
                        )
                        .child(div().flex_none().child(format!(
                            "{} / {}",
                            num(lang, done),
                            num(lang, total)
                        ))),
                )
                .child(
                    div()
                        .h(px(2.0))
                        .bg(rgb(BORDER()))
                        .child(div().h_full().w(gpui::relative(frac)).bg(rgb(ACCENT()))),
                )
        };
        let reading_name = self
            .scanning
            .and_then(|(id, _)| self.roots.iter().find(|r| r.id == id))
            .map(|r| r.name.clone());
        let note = if on_battery {
            t(lang, "on_battery")
        } else {
            t(lang, "usable_now")
        };
        Some(
            div()
                .flex_none()
                .px(px(SIDE_X))
                .py_3()
                .border_t_1()
                .border_color(rgb(BORDER()))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .when_some(reading, |d, found| {
                    d.child(
                        div()
                            .text_xs()
                            .flex()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_color(rgb(DIM()))
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(match &reading_name {
                                        Some(n) => format!("{} {n}", t(lang, "reading")),
                                        None => t(lang, "looking").to_string(),
                                    }),
                            )
                            .child(div().flex_none().child(num(lang, found as i64))),
                    )
                })
                .when(s.analyzed < s.files, |d| {
                    d.child(line(t(lang, "analyzed"), s.analyzed, s.files))
                })
                .when_some(download, |d, text| {
                    d.child(div().text_xs().text_color(rgb(DIM())).child(text))
                })
                .when(ai && s.embedded < s.files, |d| {
                    d.child(line(t(lang, "heard_by_ai"), s.embedded, s.files))
                })
                .child(div().text_xs().text_color(rgb(FAINT())).child(note))
                .child(
                    div().flex().child(
                        div()
                            .id("pause")
                            .text_xs()
                            .text_color(rgb(DIM()))
                            .cursor_pointer()
                            .underline()
                            .hover(|s| s.text_color(rgb(TEXT())))
                            .child(if paused {
                                t(lang, "resume")
                            } else {
                                t(lang, "pause")
                            })
                            .on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_pause(cx)),
                            ),
                    ),
                ),
        )
    }

    /// How many filters are on.
    fn filter_count(&self) -> usize {
        let q = &self.query;
        [
            q.kind.is_some(),
            q.instrument.is_some(),
            q.genre.is_some(),
            q.key.is_some(),
            q.bpm_min.is_some() || q.bpm_max.is_some(),
        ]
        .iter()
        .filter(|on| **on)
        .count()
    }

    /// The order of the list, as a button that opens the sort menu.
    fn list_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let q = &self.query;
        let sort_button = base_button("sort")
            .border_1()
            .border_color(rgb(if self.sort_menu { DIM() } else { BORDER() }))
            .text_color(rgb(TEXT()))
            .hover(|s| s.border_color(rgb(DIM())))
            .child(
                div()
                    .text_color(rgb(DIM()))
                    .child(format!("{}:", t(lang, "sort_by"))),
            )
            .child(sort_name(lang, q.sort))
            .when(q.sort != Sort::Random, |d| {
                d.child(icon(
                    if q.desc { "arrow-down" } else { "arrow-up" },
                    12.0,
                    DIM(),
                ))
            })
            .child(icon("chevron", 11.0, DIM()))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                if !this.just_closed("sort") {
                    this.sort_menu = !this.sort_menu;
                    this.filter_menu = None;
                }
                cx.notify();
            }));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .child(icon_button("shuffle", "shuffle", DIM()).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| this.set_sort(Sort::Random, cx)),
            ))
            .child(
                div()
                    .relative()
                    .child(sort_button)
                    .when(self.sort_menu, |d| d.child(self.sort_menu(cx))),
            )
    }

    /// The list of orders under the sort button, then which way round.
    fn sort_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let q = &self.query;
        let item = |id: &'static str, text: String, on: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .h(px(30.0))
                .rounded(px(3.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(ROW_HOVER())))
                .child(div().flex_1().child(text))
                .when(on, |d| d.child(icon("check", 13.0, ACCENT())))
        };
        let mut menu = div()
            .id("sort-menu")
            .absolute()
            .top(px(32.0))
            .right_0()
            .w(px(200.0))
            .p_1()
            .rounded(px(4.0))
            .bg(rgb(BG()))
            .border_1()
            .border_color(rgb(BORDER()))
            .shadow_md()
            .occlude()
            .text_sm()
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.sort_menu = false;
                this.closed_now("sort");
                cx.notify();
            }));
        for (sort, id) in SORTS {
            menu = menu.child(
                item(id, sort_name(lang, sort).to_string(), q.sort == sort).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        if this.query.sort == sort && sort != Sort::Random {
                            this.sort_menu = false;
                            cx.notify();
                        } else {
                            this.set_sort(sort, cx)
                        }
                    },
                )),
            );
        }
        if q.sort != Sort::Random {
            menu = menu
                .child(div().my_1().h(px(1.0)).bg(rgb(BORDER())))
                .child(
                    item("sort-asc", format!("↑  {}", t(lang, "ascending")), !q.desc).on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.set_desc(false, cx)),
                    ),
                )
                .child(
                    item("sort-desc", format!("↓  {}", t(lang, "descending")), q.desc).on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.set_desc(true, cx)),
                    ),
                );
        }
        deferred(menu).with_priority(1)
    }

    fn page_title(&self) -> String {
        let lang = self.lang;
        match &self.place {
            Place::All => t(lang, "sounds").into(),
            Place::Packs => t(lang, "packs").into(),
            Place::Pack { dir, .. } => self
                .open_pack_info()
                .map(|p| p.name.clone())
                .unwrap_or_else(|| dir.rsplit('/').next().unwrap_or_default().to_string()),
            Place::Favorites => t(lang, "favorites").into(),
            Place::Recent => t(lang, "recent").into(),
            Place::Duplicates => t(lang, "duplicates").into(),
            Place::Root(id) => self
                .roots
                .iter()
                .find(|r| r.id == *id)
                .map(|r| r.name.clone())
                .unwrap_or_default(),
            Place::Collection(id) => self
                .collections
                .iter()
                .find(|c| c.id == *id)
                .map(|c| c.name.clone())
                .unwrap_or_default(),
        }
    }

    /// "4.812 de 120.500 samples" when filters or a search narrow the list,
    /// or the exact count when they don't.
    fn shown_of_total(&self) -> String {
        let lang = self.lang;
        let shown = self.rows.len() as i64;
        let total = match &self.place {
            Place::All => Some(self.total_files()),
            Place::Root(id) => self.roots.iter().find(|r| r.id == *id).map(|r| r.files),
            Place::Pack { .. } => self.open_pack_info().map(|p| p.files),
            Place::Collection(id) => self
                .collections
                .iter()
                .find(|c| c.id == *id)
                .map(|c| c.files),
            _ => None,
        };
        let narrowed = self.filter_count() > 0
            || !self.query.text.trim().is_empty()
            || !matches!(self.mode, Mode::Normal);
        match total {
            Some(total) if narrowed && total > shown => format!(
                "{} {} {} {}",
                num(lang, shown),
                t(lang, "of"),
                num(lang, total),
                t(lang, if total == 1 { "sample" } else { "samples" }).to_lowercase()
            ),
            Some(total) => format!(
                "{} {}",
                num(lang, total.max(shown)),
                t(
                    lang,
                    if total.max(shown) == 1 {
                        "sample"
                    } else {
                        "samples"
                    }
                )
                .to_lowercase()
            ),
            None => count(lang, shown, "sample", "samples"),
        }
    }

    fn page_header(&self, packs_page: bool, cx: &mut Context<Self>) -> AnyElement {
        let lang = self.lang;
        if let Place::Pack { root, dir } = &self.place {
            return self.pack_header(*root, dir, cx).into_any_element();
        }
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap_1()
            .px(px(PAGE_X))
            .pt(px(22.0))
            .pb_4()
            .child(
                div()
                    .text_size(px(26.0))
                    .font_weight(FontWeight::BOLD)
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .overflow_hidden()
                    .child(self.page_title()),
            )
            .when(packs_page, |d| {
                d.child(div().text_xs().text_color(rgb(DIM())).child(format!(
                    "{} · {}",
                    count(lang, self.packs.len() as i64, "pack", "packs"),
                    t(lang, "packs_hint")
                )))
            })
            .into_any_element()
    }

    /// The filters as rounded buttons, each opening its menu, then the count
    /// and the order of the list.
    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let q = &self.query;
        let inst = q.instrument.as_deref().map(|i| label(lang, i));
        let genre = q.genre.as_deref().map(|g| label(lang, g));
        let key = q.key.map(|(tn, m)| {
            let k = key_label(tn, m);
            if q.compatible_keys {
                format!("{k} +")
            } else {
                k
            }
        });
        let bpm = (q.bpm_min.is_some() || q.bpm_max.is_some()).then(|| {
            let mut b = bpm_text(q.bpm_min, q.bpm_max);
            if q.bpm_half_double {
                b.push_str(" ×½ ×2");
            }
            b
        });
        let kind = q.kind.map(|k| match k {
            Kind::Loop => t(lang, "loops").to_string(),
            Kind::OneShot => t(lang, "one_shots").to_string(),
        });
        let any = self.filter_count() > 0;
        let chips = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(self.filter_button(FilterMenu::Instrument, t(lang, "instruments"), inst, cx))
            .child(self.filter_button(FilterMenu::Genre, t(lang, "genres"), genre, cx))
            .child(self.filter_button(FilterMenu::Key, t(lang, "key"), key, cx))
            .child(self.filter_button(FilterMenu::Bpm, "BPM", bpm, cx))
            .child(self.filter_button(FilterMenu::Kind, t(lang, "all_types"), kind, cx))
            .when(any, |d| {
                d.child(
                    div()
                        .id("f-clear")
                        .px_2()
                        .text_xs()
                        .text_color(rgb(DIM()))
                        .cursor_pointer()
                        .hover(|s| s.text_color(rgb(TEXT())).underline())
                        .child(t(lang, "clear_filters"))
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| this.clear_filters(cx)),
                        ),
                )
            });
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap_3()
            .px(px(PAGE_X))
            .pb_2()
            .child(chips)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .text_xs()
                            .text_color(rgb(DIM()))
                            .child(self.shown_of_total()),
                    )
                    .child(self.list_controls(cx)),
            )
    }

    /// One filter's button: its name, or what is picked, filled while on.
    fn filter_button(
        &self,
        which: FilterMenu,
        name: &'static str,
        value: Option<String>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let on = value.is_some();
        let open = self.filter_menu == Some(which);
        let button = base_button(("filter", which as usize))
            .border_1()
            .when(on, |d| {
                d.bg(rgb(ACCENT()))
                    .border_color(rgb(ACCENT()))
                    .text_color(rgb(ON_ACCENT()))
            })
            .when(!on, |d| {
                d.border_color(rgb(if open { DIM() } else { BORDER() }))
                    .text_color(rgb(TEXT()))
                    .hover(|s| s.border_color(rgb(DIM())))
            })
            .child(value.unwrap_or_else(|| name.to_string()))
            .child(icon("chevron", 10.0, if on { ON_ACCENT() } else { DIM() }))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if this.just_closed(FILTER_MENU_IDS[which as usize]) {
                    cx.notify();
                } else {
                    this.toggle_filter_menu(which, cx)
                }
            }));
        div()
            .relative()
            .child(button)
            .when(open, |d| d.child(self.filter_menu_view(which, cx)))
    }

    fn pack_header(&self, root: i64, pack_dir: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let pack = self.open_pack_info();
        let mut facts = Vec::new();
        if let Some(p) = pack {
            facts.push(count(lang, p.files, "sample", "samples"));
            if p.loops > 0 {
                facts.push(count(lang, p.loops, "loop", "loops"));
            }
            if p.one_shots > 0 {
                facts.push(count(lang, p.one_shots, "one_shot", "one_shots"));
            }
        }
        let folder = self
            .roots
            .iter()
            .find(|r| r.id == root)
            .map(|r| r.name.clone())
            .unwrap_or_default();
        let dir = pack.map(|p| p.dir.clone());
        let first = self.rows.first().map(|r| r.id);
        div()
            .flex()
            .flex_none()
            .items_end()
            .gap_5()
            .px(px(PAGE_X))
            .pt(px(22.0))
            .pb_5()
            .child(self.cover(root, pack_dir, 156.0))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .overflow_hidden()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(DIM()))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(format!("{} · {folder}", t(lang, "pack"))),
                    )
                    .child(
                        div()
                            .text_size(px(28.0))
                            .font_weight(FontWeight::BOLD)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(self.page_title()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(DIM()))
                            .child(facts.join(" · ")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .pt_3()
                            .when_some(first, |d, id| {
                                d.child(
                                    base_button("pack-play")
                                        .bg(rgb(ACCENT()))
                                        .text_color(rgb(ON_ACCENT()))
                                        .hover(|s| s.bg(rgb(ACCENT_HOVER())))
                                        .child(icon("play", 11.0, ON_ACCENT()))
                                        .child(t(lang, "play_pack"))
                                        .on_click(cx.listener(
                                            move |this, _: &ClickEvent, _, cx| {
                                                this.select(id, true, cx)
                                            },
                                        )),
                                )
                            })
                            .when_some(dir, |d, dir| {
                                d.child(
                                    button("pack-reveal", reveal_text(lang))
                                        .on_click(move |_, _, cx| cx.reveal_path(&dir)),
                                )
                            }),
                    ),
            )
    }

    /// The menu under one filter's button.
    fn filter_menu_view(&self, which: FilterMenu, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let q = &self.query;
        let kind = q.kind;
        // A pack's page counts the pack's samples, not the library's.
        let (inst_counts, genre_counts, kinds, all) = match &self.pack_facets {
            Some(f) => (
                &f.instruments[..],
                &f.genres[..],
                &f.kinds[..],
                self.open_pack_info().map_or(0, |p| p.files),
            ),
            None => (
                &self.instruments[..],
                &self.genres[..],
                &self.kinds[..],
                self.total_files(),
            ),
        };

        let kind_count = |k: Option<Kind>| -> Option<i64> {
            if kinds.is_empty() {
                return None;
            }
            Some(match k {
                None => all,
                Some(k) => kinds
                    .iter()
                    .find(|(name, _)| name == k.as_str())
                    .map_or(0, |(_, n)| *n),
            })
        };
        let n = |k: Option<Kind>| kind_count(k).map(|c| num(lang, c));
        let types = segments()
            .child(
                count_tab("k-all", t(lang, "all"), n(None), kind.is_none()).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| this.update_query(cx, |q| q.kind = None),
                )),
            )
            .child(
                count_tab(
                    "k-loop",
                    t(lang, "loops"),
                    n(Some(Kind::Loop)),
                    kind == Some(Kind::Loop),
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.update_query(cx, |q| q.kind = Some(Kind::Loop))
                })),
            )
            .child(
                count_tab(
                    "k-os",
                    t(lang, "one_shots"),
                    n(Some(Kind::OneShot)),
                    kind == Some(Kind::OneShot),
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.update_query(cx, |q| q.kind = Some(Kind::OneShot))
                })),
            );

        let exact = self.bpm_exact;
        let field = |input: &Entity<TextInput>| {
            div()
                .flex_1()
                .h(px(30.0))
                .px_2()
                .flex()
                .items_center()
                .rounded(px(4.0))
                .bg(rgb(FIELD()))
                .border_1()
                .border_color(rgb(BORDER()))
                .child(input.clone())
        };
        let mut bpm = div().flex().flex_col().gap_2().child(
            segments()
                .child(segment("bpm-range", t(lang, "range"), !exact).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| this.set_bpm_exact(false, cx)),
                ))
                .child(segment("bpm-exact", t(lang, "exact"), exact).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| this.set_bpm_exact(true, cx)),
                )),
        );
        if exact {
            bpm = bpm.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(icon_button("bpm-down", "minus", DIM()).on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.step_exact_bpm(-1.0, cx)),
                    ))
                    .child(field(&self.bpm_exact_input))
                    .child(icon_button("bpm-up", "plus", DIM()).on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.step_exact_bpm(1.0, cx)),
                    )),
            );
        } else {
            let mut presets = div().flex().flex_wrap().gap_1();
            for (i, (lo, hi)) in BPMS.iter().copied().enumerate() {
                let on = q.bpm_min == Some(lo) && q.bpm_max == Some(hi);
                presets = presets.child(chip(("bpm", i), format!("{lo:.0}–{hi:.0}"), on).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.bpm_from_input
                            .update(cx, |i, cx| i.set_text(format!("{lo}"), cx));
                        this.bpm_to_input
                            .update(cx, |i, cx| i.set_text(format!("{hi}"), cx));
                        this.update_query(cx, |q| {
                            q.bpm_min = Some(lo);
                            q.bpm_max = Some(hi);
                        })
                    }),
                ));
            }
            bpm = bpm
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(field(&self.bpm_from_input))
                        .child(div().text_xs().text_color(rgb(FAINT())).child("–"))
                        .child(field(&self.bpm_to_input)),
                )
                .child(presets);
        }
        bpm = bpm.child(
            toggle_row("bpm-half", t(lang, "half_double"), q.bpm_half_double).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.update_query(cx, |q| q.bpm_half_double = !q.bpm_half_double)
                }),
            ),
        );

        // Black keys over white keys, like a keyboard.
        let note = |n: u8, cx: &mut Context<Self>| {
            let on = q.key.is_some_and(|k| k.0 == n);
            div()
                .id(("key", n as usize))
                .flex_none()
                .size(px(30.0))
                .rounded(px(3.0))
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .cursor_pointer()
                .border_1()
                .when(on, |d| {
                    d.bg(rgb(ACCENT()))
                        .border_color(rgb(ACCENT()))
                        .text_color(rgb(ON_ACCENT()))
                })
                .when(!on, |d| {
                    d.border_color(rgb(BORDER()))
                        .text_color(rgb(TEXT()))
                        .hover(|s| s.bg(rgb(BUTTON_HOVER())))
                })
                .child(note_label(n))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let minor = this.key_minor;
                    this.update_query(cx, |q| {
                        q.key = (q.key.map(|k| k.0) != Some(n)).then_some((n, minor));
                    })
                }))
        };
        let gap = || div().flex_none().w(px(30.0));
        let sharps = div()
            .flex()
            .gap_1()
            .pl(px(17.0))
            .child(note(1, cx))
            .child(note(3, cx))
            .child(gap())
            .child(note(6, cx))
            .child(note(8, cx))
            .child(note(10, cx));
        let mut naturals = div().flex().gap_1();
        for n in [0u8, 2, 4, 5, 7, 9, 11] {
            naturals = naturals.child(note(n, cx));
        }
        let minor = self.key_minor;
        let modes =
            segments()
                .child(segment("key-major", t(lang, "major"), !minor).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| this.set_key_minor(false, cx)),
                ))
                .child(segment("key-minor", t(lang, "minor"), minor).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| this.set_key_minor(true, cx)),
                ));
        let flat = flats();
        let notation = segments()
            .w(px(76.0))
            .child(
                segment("n-sharp", "#", !flat)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.set_flats(false, cx))),
            )
            .child(
                segment("n-flat", "b", flat)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.set_flats(true, cx))),
            );

        const FEW: usize = 12;
        let all_inst = self.all_instruments;
        let shown_inst = if all_inst { 60 } else { FEW };
        let mut instruments = div().flex().flex_wrap().gap_1();
        for (i, (inst, count)) in inst_counts.iter().take(shown_inst).enumerate() {
            let on = q.instrument.as_deref() == Some(inst.as_str());
            let value = inst.clone();
            instruments = instruments.child(
                chip(
                    ("inst", i),
                    format!("{} {}", label(lang, inst), num(lang, *count)),
                    on,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let v = value.clone();
                    this.update_query(cx, |q| {
                        q.instrument = (q.instrument.as_deref() != Some(&v)).then_some(v)
                    })
                })),
            );
        }
        let hidden = inst_counts.len().min(60).saturating_sub(FEW);
        if hidden > 0 {
            instruments = instruments.child(
                div()
                    .id("inst-more")
                    .px_2()
                    .py(px(3.0))
                    .text_xs()
                    .text_color(rgb(ACCENT()))
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .child(if all_inst {
                        t(lang, "show_less").to_string()
                    } else {
                        format!("{} {hidden}", t(lang, "show_more"))
                    })
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.all_instruments = !this.all_instruments;
                        cx.notify();
                    })),
            );
        }
        let mut genres = div().flex().flex_wrap().gap_1();
        for (i, (g, count)) in genre_counts.iter().take(30).enumerate() {
            let on = q.genre.as_deref() == Some(g.as_str());
            let value = g.clone();
            genres = genres.child(
                chip(
                    ("genre", i),
                    format!("{} {}", label(lang, g), num(lang, *count)),
                    on,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let v = value.clone();
                    this.update_query(cx, |q| {
                        q.genre = (q.genre.as_deref() != Some(&v)).then_some(v)
                    })
                })),
            );
        }
        let key = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .pb_1()
                    .child(div().flex_1().child(panel_title(t(lang, "key"))))
                    .child(notation),
            )
            .child(sharps)
            .child(naturals)
            .child(div().pt_2().child(modes))
            .child(
                toggle_row("key-compat", t(lang, "compatible"), q.compatible_keys).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.update_query(cx, |q| q.compatible_keys = !q.compatible_keys)
                    }),
                ),
            );
        let (width, body, on) = match which {
            FilterMenu::Instrument => (
                340.0,
                div()
                    .child(panel_title(t(lang, "instruments")))
                    .child(instruments)
                    .into_any_element(),
                q.instrument.is_some(),
            ),
            FilterMenu::Genre => (
                340.0,
                div()
                    .child(panel_title(t(lang, "genres")))
                    .child(genres)
                    .into_any_element(),
                q.genre.is_some(),
            ),
            FilterMenu::Key => (290.0, key.into_any_element(), q.key.is_some()),
            FilterMenu::Bpm => (
                290.0,
                bpm.into_any_element(),
                q.bpm_min.is_some() || q.bpm_max.is_some(),
            ),
            FilterMenu::Kind => (
                320.0,
                div()
                    .child(panel_title(t(lang, "col_type")))
                    .child(types)
                    .into_any_element(),
                q.kind.is_some(),
            ),
        };
        let menu = div()
            .id("filter-menu")
            .absolute()
            .top(px(36.0))
            .left_0()
            .w(px(width))
            .max_h(px(420.0))
            .overflow_y_scroll()
            .p_3()
            .rounded(px(8.0))
            .bg(rgb(BG()))
            .border_1()
            .border_color(rgb(BORDER()))
            .shadow_lg()
            .occlude()
            .flex()
            .flex_col()
            .gap_3()
            .text_sm()
            .on_mouse_down_out(cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                if this.filter_menu == Some(which) {
                    this.filter_menu = None;
                    this.closed_now(FILTER_MENU_IDS[which as usize]);
                    cx.notify();
                }
            }))
            .child(body)
            .when(on, |d| {
                d.child(
                    div()
                        .flex()
                        .pt_1()
                        .border_t_1()
                        .border_color(rgb(BORDER()))
                        .child(
                            div()
                                .id("menu-clear")
                                .pt_2()
                                .text_xs()
                                .text_color(rgb(DIM()))
                                .cursor_pointer()
                                .hover(|s| s.text_color(rgb(TEXT())).underline())
                                .child(t(lang, "clear"))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    if which == FilterMenu::Bpm {
                                        this.clear_bpm_inputs(cx);
                                    }
                                    this.update_query(cx, |q| match which {
                                        FilterMenu::Instrument => q.instrument = None,
                                        FilterMenu::Genre => q.genre = None,
                                        FilterMenu::Key => q.key = None,
                                        FilterMenu::Bpm => {
                                            q.bpm_min = None;
                                            q.bpm_max = None;
                                        }
                                        FilterMenu::Kind => q.kind = None,
                                    })
                                })),
                        ),
                )
            });
        deferred(menu).with_priority(1)
    }

    fn mode_banner(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let lang = self.lang;
        let text = match &self.mode {
            Mode::Normal => return None,
            Mode::Similar { name, .. } => format!("{} {name}", t(lang, "similar_to")),
            Mode::File { name, .. } => format!("{} {name}", t(lang, "similar_to")),
            Mode::Phrase { text, .. } => format!("{} \"{text}\"", t(lang, "sound_like")),
        };
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .mx(px(PAGE_X))
                .mb_3()
                .px_3()
                .py_2()
                .rounded(px(4.0))
                .bg(rgba(AI_SOFT()))
                .child(icon("sparkle", 14.0, AI()))
                .child(div().flex_1().child(text))
                .child(
                    button("close-mode", t(lang, "close"))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.exit_mode(cx))),
                )
                .with_animation(
                    "result-mode",
                    Animation::new(Duration::from_millis(120)),
                    |d, progress| d.opacity(0.76 + 0.24 * progress),
                ),
        )
    }

    /// The column names over the list. The ones that can order the list do
    /// so when clicked, and show an arrow while they do.
    fn list_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let ranked = !self.scores.is_empty();
        let q = &self.query;
        let column = |id: &'static str, text: &'static str, sort: Sort, w: Option<f32>| {
            let on = !ranked && q.sort == sort;
            div()
                .id(id)
                .flex()
                .items_center()
                .gap_1()
                .h_full()
                .whitespace_nowrap()
                .cursor_pointer()
                .hover(|s| s.text_color(rgb(TEXT())))
                .map(|d| match w {
                    Some(w) => d.flex_none().w(px(w)),
                    None => d.flex_1(),
                })
                .when(on, |d| d.text_color(rgb(TEXT())))
                .child(text)
                .when(on, |d| {
                    d.child(icon(
                        if q.desc { "arrow-down" } else { "arrow-up" },
                        11.0,
                        ACCENT(),
                    ))
                })
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_sort(sort, cx)))
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .px(px(PAGE_X))
            .h(px(30.0))
            .text_xs()
            .text_color(rgb(FAINT()))
            .border_b_1()
            .border_color(rgb(BORDER()))
            .child(div().flex_none().w(px(row_cover_side(self.compact))))
            .child(column("h-name", t(lang, "col_name"), Sort::Name, None))
            .when(ranked, |d| {
                d.child(div().flex_none().w(px(40.0)).child("%"))
            })
            .when(!self.narrow, |d| {
                d.child(div().flex_none().w(px(MINI_WAVE_W)))
            })
            .child(column(
                "h-len",
                t(lang, "col_len"),
                Sort::Duration,
                Some(52.0),
            ))
            .child(column("h-key", t(lang, "key"), Sort::Key, Some(40.0)))
            .child(column("h-bpm", "BPM", Sort::Bpm, Some(40.0)))
            .child(column(
                "h-kind",
                t(lang, "col_type"),
                Sort::Kind,
                Some(64.0),
            ))
            .child(div().flex_none().w(px(92.0)))
    }

    fn list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        uniform_list(
            "samples",
            self.rows.len(),
            cx.processor(|this, range: std::ops::Range<usize>, _window, cx| {
                this.load_mini_waves(range.clone(), cx);
                range
                    .map(|ix| this.render_row(ix, cx).into_any_element())
                    .collect::<Vec<AnyElement>>()
            }),
        )
        .track_scroll(&self.scroll)
        .flex_1()
    }

    /// The short waveform drawn in a row.
    fn mini_wave(&self, id: i64, progress: Option<f32>) -> impl IntoElement {
        let bars: Vec<f32> = self
            .mini_waves
            .get(&id)
            .and_then(|w| w.clone())
            .unwrap_or_default();
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let n = bars.len();
                if n == 0 {
                    return;
                }
                let x0 = f32::from(bounds.origin.x);
                let y0 = f32::from(bounds.origin.y);
                let w = f32::from(bounds.size.width);
                let h = f32::from(bounds.size.height);
                let step = w / n as f32;
                let played = progress.map(|p| (p * n as f32) as usize);
                for (i, v) in bars.iter().enumerate() {
                    let bh = (v.clamp(0.0, 1.0) * h).max(1.5);
                    let color = if played.is_some_and(|p| i <= p) {
                        rgb(WAVE_PLAYED())
                    } else {
                        rgb(WAVE())
                    };
                    window.paint_quad(fill(
                        Bounds::new(
                            point(px(x0 + i as f32 * step), px(y0 + (h - bh) / 2.0)),
                            size(px((step * 0.6).max(1.0)), px(bh)),
                        ),
                        color,
                    ));
                }
            },
        )
        .flex_none()
        .w(px(MINI_WAVE_W))
        .h(px(26.0))
    }

    fn render_row(&self, ix: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let row: &Row = &self.rows[ix];
        let id = row.id;
        let selected = self.selected == Some(id) || self.marked.contains(&id);
        let playing = self.sounding(id);
        let kind = match row.kind {
            Some(Kind::Loop) => t(lang, "loop"),
            Some(Kind::OneShot) => t(lang, "oneshot"),
            None => "",
        };
        let inst_color = match row.instrument_src {
            Some(Source::Ai) => AI(),
            Some(Source::User) => USER(),
            _ => DIM(),
        };
        let inst = row.instrument.as_deref().map(|i| label(lang, i));
        // The folder inside the pack, or the pack when the file sits in it.
        let inner = if row.pack_dir.is_empty() {
            row.folder.as_str()
        } else {
            row.folder
                .strip_prefix(row.pack_dir.as_str())
                .map_or(row.folder.as_str(), |f| f.trim_start_matches('/'))
        };
        let place_text = if inner.is_empty() {
            row.pack.clone()
        } else {
            format!("{} / {inner}", row.pack)
        };
        // A sound's match is its centered similarity, as it is. A phrase's
        // shows relative to the best match, since raw similarity between a
        // phrase and a sound is small even for a good match.
        let score = self.scores.get(&id).map(|s| {
            if matches!(self.mode, Mode::Phrase { .. }) {
                let best = self.scores.values().copied().fold(f32::MIN, f32::max);
                if best > 0.0 { s / best } else { 0.0 }
            } else {
                s.clamp(0.0, 1.0)
            }
        });
        let progress = if playing { self.play_position() } else { None };
        let row_h = if self.compact { ROW_H_COMPACT } else { ROW_H };
        let cover_side = row_cover_side(self.compact);
        let (root, pack_dir) = (row.root_id, row.pack_dir.clone());
        let pack_dir_2 = pack_dir.clone();
        div()
            .id(("row", id as u64))
            .relative()
            .w_full()
            .h(px(row_h))
            .px(px(PAGE_X))
            .flex()
            .items_center()
            .gap_3()
            .text_sm()
            .cursor_pointer()
            .border_b_1()
            .border_color(rgb(BORDER()))
            .when(selected, |d| {
                d.bg(rgb(ROW_SELECTED())).child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(7.0))
                        .bottom(px(7.0))
                        .w(px(2.0))
                        .rounded(px(1.0))
                        .bg(rgb(ACCENT())),
                )
            })
            .when(!selected, |d| d.hover(|s| s.bg(rgb(ROW_HOVER()))))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus, cx);
                    this.row_pressed(ix, ev.position, ev.modifiers, cx)
                }),
            )
            .child(
                div()
                    .id(("cover", id as u64))
                    .relative()
                    .flex_none()
                    .size(px(cover_side))
                    .cursor_pointer()
                    .child(self.cover(row.root_id, &row.pack_dir, cover_side))
                    .when(playing, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full()
                                .rounded(px(3.0))
                                .bg(rgba(OVERLAY()))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon("pause", 13.0, 0xffffff)),
                        )
                    })
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.open_pack_of(root, &pack_dir, cx)
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .overflow_hidden()
                            .when(playing || selected, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .child(row.name.clone()),
                    )
                    .when(!self.compact, |d| {
                        d.child(
                            div()
                                .flex()
                                .gap_1()
                                .text_xs()
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .when_some(inst, |d, i| {
                                    d.child(div().flex_none().text_color(rgb(inst_color)).child(i))
                                        .child(
                                            div().flex_none().text_color(rgb(FAINT())).child("·"),
                                        )
                                })
                                .child(
                                    div()
                                        .id(("pack-link", id as u64))
                                        .text_color(rgb(DIM()))
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .cursor_pointer()
                                        .hover(|s| s.text_color(rgb(TEXT())).underline())
                                        .child(place_text)
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .on_click(cx.listener(
                                            move |this, _: &ClickEvent, _, cx| {
                                                this.open_pack_of(root, &pack_dir_2, cx)
                                            },
                                        )),
                                ),
                        )
                    }),
            )
            .when_some(score, |d, s| {
                d.child(
                    div()
                        .flex_none()
                        .w(px(40.0))
                        .text_xs()
                        .text_color(rgb(AI()))
                        .child(format!("{:.0}", (s.clamp(0.0, 1.0)) * 100.0)),
                )
            })
            .when(score.is_none() && !self.scores.is_empty(), |d| {
                d.child(div().flex_none().w(px(40.0)))
            })
            .when(!self.narrow, |d| d.child(self.mini_wave(id, progress)))
            .child(
                div()
                    .flex_none()
                    .w(px(52.0))
                    .text_xs()
                    .text_color(rgb(DIM()))
                    .child(duration_text(lang, row.duration)),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(40.0))
                    .text_xs()
                    .text_color(rgb(DIM()))
                    .child(row.key.map(|(t, m)| key_label(t, m)).unwrap_or_default()),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(40.0))
                    .text_xs()
                    .text_color(rgb(DIM()))
                    .child(row.bpm.map(|b| format!("{b:.0}")).unwrap_or_default()),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(64.0))
                    .text_xs()
                    .text_color(rgb(DIM()))
                    .child(kind),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(92.0))
                    .flex()
                    .justify_end()
                    .child(
                        icon_button(("sim", id as u64), "similar", DIM())
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.find_similar(id, cx)
                            })),
                    )
                    .child(
                        icon_button(
                            ("fav", id as u64),
                            if row.favorite { "heart-fill" } else { "heart" },
                            if row.favorite { TEXT() } else { DIM() },
                        )
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| this.toggle_favorite(id, cx),
                        )),
                    )
                    .child(
                        div()
                            .relative()
                            .child(
                                icon_button(("more", id as u64), "more", DIM())
                                    .when(self.row_menu == Some(id), |d| d.bg(rgb(BUTTON())))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        if this.just_closed("row") {
                                            cx.notify();
                                        } else {
                                            this.toggle_row_menu(id, cx)
                                        }
                                    })),
                            )
                            .when(self.row_menu == Some(id), |d| {
                                d.child(self.row_menu_view(row, cx))
                            }),
                    ),
            )
    }

    /// The "more" menu of a row: similar sounds, collections, what the
    /// sound is, and where it is on disk.
    fn row_menu_view(&self, row: &Row, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let id = row.id;
        let item = |key: (&'static str, u64), text: String| {
            div()
                .id(key)
                .flex()
                .items_center()
                .gap_2()
                .h(px(30.0))
                .px(px(10.0))
                .rounded(px(4.0))
                .text_sm()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(BUTTON())))
                .child(div().flex_1().whitespace_nowrap().child(text))
        };
        let sub = |key: (&'static str, u64), text: String, value: String| {
            item(key, text).child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_xs()
                    .text_color(rgb(DIM()))
                    .child(value)
                    .child(icon("forward", 11.0, DIM())),
            )
        };
        let line = || div().my_1().h(px(1.0)).bg(rgb(BORDER()));
        let mut menu = div()
            .id("row-menu")
            .w(px(250.0))
            .max_h(px(420.0))
            .overflow_y_scroll()
            .p_1()
            .rounded(px(8.0))
            .bg(rgb(BG()))
            .border_1()
            .border_color(rgb(BORDER()))
            .shadow_lg()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                if this.row_menu.is_some() {
                    this.closed_now("row");
                    this.close_row_menu(cx);
                }
            }));
        match self.correcting {
            Some(field) => {
                let title = match field {
                    "instrument" => t(lang, "instrument"),
                    "genre" => t(lang, "genre"),
                    _ => t(lang, "add_to_collection"),
                };
                menu = menu.child(
                    item(("rm-back", 0), title.to_string())
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(icon("back", 11.0, DIM()))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.correcting = None;
                            cx.notify();
                        })),
                );
                menu = menu.child(line());
                if field == "collection" {
                    let inside = self.lib.collections_of(id).unwrap_or_default();
                    if self.collections.is_empty() {
                        menu = menu.child(
                            div()
                                .px(px(10.0))
                                .py_2()
                                .text_xs()
                                .text_color(rgb(DIM()))
                                .child(t(lang, "no_collections_yet")),
                        );
                    }
                    for c in &self.collections {
                        let cid = c.id;
                        let on = inside.contains(&cid);
                        menu = menu.child(
                            item(("rm-coll", cid as u64), c.name.clone())
                                .when(on, |d| d.child(icon("check", 12.0, TEXT())))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.toggle_in_collection(cid, id, cx)
                                })),
                        );
                    }
                } else {
                    let (table, now) = if field == "instrument" {
                        (soundcrate_core::tags::INSTRUMENTS, row.instrument.clone())
                    } else {
                        (soundcrate_core::tags::GENRES, row.genre.clone())
                    };
                    let mut chips = div().flex().flex_wrap().gap_1().p_2().child(
                        chip("fix-auto", t(lang, "auto_value"), false).on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                this.correct(id, field, None, cx);
                                this.close_row_menu(cx);
                            },
                        )),
                    );
                    for (i, (value, _)) in table.iter().enumerate() {
                        let on = now.as_deref() == Some(*value);
                        chips = chips.child(chip(("fix", i), label(lang, value), on).on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.correct(id, field, Some(value), cx);
                                this.close_row_menu(cx);
                            }),
                        ));
                    }
                    menu = menu.child(chips);
                }
            }
            None => {
                let inst = row
                    .instrument
                    .as_deref()
                    .map(|i| label(lang, i))
                    .unwrap_or_default();
                let genre = row
                    .genre
                    .as_deref()
                    .map(|g| label(lang, g))
                    .unwrap_or_default();
                let path = row.path.clone();
                menu = menu
                    .child(
                        item(("rm-sim", 0), t(lang, "similar").into()).on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                this.close_row_menu(cx);
                                this.find_similar(id, cx)
                            },
                        )),
                    )
                    .child(
                        sub(
                            ("rm-coll-open", 0),
                            t(lang, "add_to_collection").into(),
                            String::new(),
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.correcting = Some("collection");
                                cx.notify();
                            },
                        )),
                    )
                    .child(line())
                    .child(
                        div()
                            .px(px(10.0))
                            .pt_1()
                            .pb(px(6.0))
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(DIM()))
                                    .child(t(lang, "this_sound_is")),
                            )
                            .child(
                                segments()
                                    .child(
                                        segment(
                                            "rm-os",
                                            t(lang, "oneshot"),
                                            row.kind == Some(Kind::OneShot),
                                        )
                                        .on_click(
                                            cx.listener(move |this, _: &ClickEvent, _, cx| {
                                                this.set_kind(id, Kind::OneShot, cx)
                                            }),
                                        ),
                                    )
                                    .child(
                                        segment(
                                            "rm-loop",
                                            t(lang, "loop"),
                                            row.kind == Some(Kind::Loop),
                                        )
                                        .on_click(
                                            cx.listener(move |this, _: &ClickEvent, _, cx| {
                                                this.set_kind(id, Kind::Loop, cx)
                                            }),
                                        ),
                                    ),
                            ),
                    )
                    .child(
                        sub(("rm-inst", 0), t(lang, "instrument").into(), inst).on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.correcting = Some("instrument");
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        sub(("rm-genre", 0), t(lang, "genre").into(), genre).on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.correcting = Some("genre");
                                cx.notify();
                            },
                        )),
                    )
                    .child(line())
                    .child(item(("rm-reveal", 0), reveal_text(lang).into()).on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.reveal(id, cx)),
                    ))
                    .child(item(("rm-copy", 0), t(lang, "copy_path").into()).on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.copy_path(id, cx)),
                    ));
                let _ = path;
            }
        }
        div().absolute().top(px(30.0)).right_0().child(
            deferred(
                anchored()
                    .anchor(Anchor::TopRight)
                    .snap_to_window_with_margin(px(8.0))
                    .child(menu),
            )
            .with_priority(2),
        )
    }

    /// Packs whose name has the search text, by their place in `packs`.
    fn shown_packs(&self) -> Vec<usize> {
        let needle = self.query.text.trim().to_lowercase();
        self.packs
            .iter()
            .enumerate()
            .filter(|(_, p)| needle.is_empty() || p.name.to_lowercase().contains(&needle))
            .map(|(i, _)| i)
            .collect()
    }

    /// The pack covers, a row of them at a time, so only the rows on screen
    /// are drawn even with thousands of packs.
    fn packs_grid(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let packs = self.shown_packs();
        if packs.is_empty() {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(DIM()))
                .child(t(self.lang, "no_packs"))
                .into_any_element();
        }
        let room = width - 2.0 * (PAGE_X - 8.0);
        let cols = (room / PACK_CARD_W).floor().max(1.0) as usize;
        // The cards share the whole width, so no empty strip is left on
        // the right of the grid.
        let card_w = pack_card_width(room, cols);
        let lines = packs.len().div_ceil(cols);
        uniform_list(
            "packs-grid",
            lines,
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                let packs = this.shown_packs();
                range
                    .map(|line| {
                        let mut row = div().flex().gap_4().px(px(PAGE_X - 8.0)).pb_4();
                        for &pi in packs.iter().skip(line * cols).take(cols) {
                            row = row.child(this.pack_card(pi, card_w, cx));
                        }
                        row.into_any_element()
                    })
                    .collect::<Vec<AnyElement>>()
            }),
        )
        .track_scroll(&self.packs_scroll)
        .flex_1()
        .into_any_element()
    }

    fn pack_card(&self, i: usize, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let lang = self.lang;
        let p = &self.packs[i];
        let (root, rel) = (p.root_id, p.rel.clone());
        div()
            .id(("pack", i))
            .w(px(width))
            .p_2()
            .rounded(px(4.0))
            .flex()
            .flex_col()
            .gap_1()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(ROW_HOVER())))
            .child(self.cover(p.root_id, &p.rel, width - 16.0))
            .child(
                div()
                    .pt_1()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(p.name.clone()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(DIM()))
                    .child(count(lang, p.files, "sample", "samples")),
            )
            .on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.open_pack(root, &rel, cx)),
            )
            .into_any_element()
    }

    /// Samples in the library, from whichever count came in last: the
    /// counts, the folders in the side bar, or the list itself.
    fn total_files(&self) -> i64 {
        let roots: i64 = self
            .roots
            .iter()
            .filter(|r| r.online)
            .map(|r| r.files)
            .sum();
        self.stats.files.max(roots)
    }

    /// The library has samples that the list hasn't read yet, with nothing
    /// that would hide them.
    fn waiting_for_rows(&self) -> bool {
        self.total_files() > 0
            && self.place == Place::All
            && self.filter_count() == 0
            && self.query.text.trim().is_empty()
            && matches!(self.mode, Mode::Normal)
    }

    fn empty(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let body = if self.roots.is_empty() {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .max_w(px(440.0))
                .child(img(LOGO.clone()).size(px(64.0)))
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t(lang, "empty_title")),
                )
                .child(
                    div()
                        .text_color(rgb(DIM()))
                        .text_center()
                        .child(t(lang, "empty_body")),
                )
                .child(
                    primary("empty-add", format!("+ {}", t(lang, "add_folder")))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.add_folder(cx))),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(FAINT()))
                        .child(t(lang, "drop_hint")),
                )
        } else {
            div().text_color(rgb(DIM())).child(
                if self.loaded && self.scanning.is_none() && !self.waiting_for_rows() {
                    t(lang, "no_results")
                } else {
                    "…"
                },
            )
        };
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .child(body)
    }

    fn waveform(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let peaks = match (&self.waveform, self.selected) {
            (Some((id, p)), Some(sel)) if *id == sel => p.clone(),
            _ => Vec::new(),
        };
        let progress = if self.playing == self.selected {
            self.play_position()
        } else {
            None
        };
        let section = self.selection;
        let cell = self.wave_bounds.clone();
        div()
            .id("wave")
            .flex_1()
            .h(px(36.0))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| this.wave_down(ev.position, cx)),
            )
            .child(
                canvas(
                    move |bounds, _, _| cell.set(Some(bounds)),
                    move |bounds, _, window, _| {
                        let x0 = f32::from(bounds.origin.x);
                        let y0 = f32::from(bounds.origin.y);
                        let w = f32::from(bounds.size.width);
                        let h = f32::from(bounds.size.height);
                        let rect = |x: f32, y: f32, rw: f32, rh: f32| {
                            Bounds::new(point(px(x), px(y)), size(px(rw.max(0.5)), px(rh.max(1.0))))
                        };
                        if let Some((a, b)) = section {
                            window.paint_quad(fill(
                                rect(x0 + a * w, y0, (b - a) * w, h),
                                rgba(SECTION()),
                            ));
                        }
                        let n = peaks.len().max(1);
                        let bw = w / n as f32;
                        let played = progress.map(|p| (p * n as f32) as usize);
                        for (i, (lo, hi)) in peaks.iter().enumerate() {
                            let top = y0 + h / 2.0 - hi * h / 2.0;
                            let bottom = y0 + h / 2.0 - lo * h / 2.0;
                            let color = if played.is_some_and(|p| i <= p) {
                                rgb(WAVE_PLAYED())
                            } else {
                                rgb(WAVE())
                            };
                            window.paint_quad(fill(
                                rect(x0 + i as f32 * bw, top, bw * 0.85, bottom - top),
                                color,
                            ));
                        }
                        if let Some(p) = progress {
                            window.paint_quad(fill(rect(x0 + p * w, y0, 1.5, h), rgb(PLAYHEAD())));
                        }
                    },
                )
                .size_full(),
            )
    }

    /// The player at the bottom, on one line: the controls, the chosen
    /// sample, its waveform to click through, and the volume.
    fn player_panel(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let row = match self.selected_row() {
            Some(r) => r.clone(),
            None => self
                .player_row
                .clone()
                .filter(|r| Some(r.id) == self.selected)?,
        };
        let lang = self.lang;
        let id = row.id;
        let playing = self.sounding(id);
        let prepared_here = self.prepared.as_ref().is_some_and(|p| p.id == id);
        let progress = if self.playing == Some(id) {
            self.play_position()
        } else {
            None
        };

        let transport = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .child(
                icon_button("p-prev", "previous", DIM())
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.step(-1, cx))),
            )
            .child(
                div()
                    .id("p-play")
                    .flex_none()
                    .size(px(36.0))
                    .rounded_full()
                    .bg(rgb(ACCENT()))
                    .hover(|s| s.bg(rgb(ACCENT_HOVER())))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(icon(
                        if playing { "pause" } else { "play" },
                        14.0,
                        ON_ACCENT(),
                    ))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_play(cx))),
            )
            .child(
                icon_button("p-next", "next", DIM())
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.step(1, cx))),
            );

        let (root, pack) = (row.root_id, row.pack_dir.clone());
        let (root2, pack2) = (row.root_id, row.pack_dir.clone());
        let cover =
            div()
                .id("p-cover")
                .flex_none()
                .cursor_pointer()
                .child(self.cover(row.root_id, &row.pack_dir, 40.0))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.open_pack_of(root2, &pack2, cx)
                }));
        let identity = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .child(cover)
            .child(
                div()
                    .w(px(if self.narrow { 138.0 } else { 200.0 }))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(row.name.clone()),
                    )
                    .child(
                        div()
                            .id("p-pack")
                            .text_xs()
                            .text_color(rgb(DIM()))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .cursor_pointer()
                            .hover(|s| s.text_color(rgb(TEXT())).underline())
                            .child(row.pack.clone())
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.open_pack_of(root, &pack, cx)
                            })),
                    ),
            )
            // Only the identity fades in. Transport, waveform and layout remain stable.
            .with_animation(
                ("player-identity", id as u64),
                Animation::new(Duration::from_millis(150)),
                |d, progress| d.opacity(0.72 + 0.28 * progress),
            );

        // Not measured yet: the file being played knows. Unknown stays blank
        // instead of a wrong 0:00.
        let total = row
            .duration
            .or_else(|| self.player.length().filter(|_| self.playing == Some(id)));
        let now = progress.zip(total).map(|(p, t)| p * t);
        let time = |secs: Option<f32>| {
            div()
                .flex_none()
                .w(px(40.0))
                .text_xs()
                .text_color(rgb(FAINT()))
                .children(secs.zip(total).map(|(s, t)| clock(lang, s, t)))
        };
        let wave = div()
            .flex_1()
            .min_w(px(120.0))
            .flex()
            .items_center()
            .gap_2()
            .child(time(now.or(total.map(|_| 0.0))).flex().justify_end())
            .child(self.waveform(cx))
            .child(time(total));

        let mut facts = Vec::new();
        if let Some((tn, m)) = row.key {
            facts.push(key_label(tn, m));
        }
        if let Some(b) = row.bpm {
            facts.push(format!("{b:.0} BPM"));
        }
        let facts = div()
            .flex_none()
            .w(px(96.0))
            .text_xs()
            .text_color(rgb(DIM()))
            .whitespace_nowrap()
            .child(facts.join(" · "));

        let mut actions = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .child(icon_button("p-sim", "similar", DIM()).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.find_similar(id, cx)),
            ))
            .child(
                icon_button(
                    "p-fav",
                    if row.favorite { "heart-fill" } else { "heart" },
                    if row.favorite { ACCENT() } else { DIM() },
                )
                .on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_favorite(id, cx)),
                ),
            );
        if prepared_here {
            let text = if self.selection.is_some() {
                t(lang, "drag_segment")
            } else {
                t(lang, "drag_adjusted")
            };
            actions = actions.child(
                base_button("p-handle")
                    .bg(rgb(ACCENT()))
                    .text_color(rgb(ON_ACCENT()))
                    .cursor_grab()
                    .child(icon("drag", 13.0, ON_ACCENT()))
                    .child(text)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.handle_pressed(cx)
                        }),
                    ),
            );
        }

        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_3()
                .h(px(68.0))
                .px_4()
                .border_t_1()
                .border_color(rgb(BORDER()))
                .bg(rgb(PANEL()))
                .child(transport)
                .child(identity)
                .child(wave)
                .child(facts)
                .child(actions)
                .child(self.volume_control(cx)),
        )
    }

    /// The speaker turns the sound off and on; the bar sets how loud.
    fn volume_control(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let v = self.player.volume();
        let cell = self.volume_bounds.clone();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .child(
                icon_button(
                    "p-mute",
                    if v > 0.0 { "volume" } else { "volume-off" },
                    DIM(),
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_mute(cx))),
            )
            .child(
                div()
                    .id("p-volume")
                    .w(px(84.0))
                    .h(px(20.0))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.volume_pressed(ev.position, cx)
                        }),
                    )
                    .child(
                        canvas(
                            move |bounds, _, _| cell.set(Some(bounds)),
                            move |bounds, _, window, _| {
                                let x0 = f32::from(bounds.origin.x);
                                let w = f32::from(bounds.size.width);
                                let mid = f32::from(bounds.origin.y)
                                    + f32::from(bounds.size.height) / 2.0;
                                let bar = |x: f32, bw: f32| {
                                    Bounds::new(
                                        point(px(x), px(mid - 1.5)),
                                        size(px(bw.max(0.0)), px(3.0)),
                                    )
                                };
                                window.paint_quad(
                                    fill(bar(x0, w), rgb(BORDER())).corner_radii(px(1.5)),
                                );
                                window.paint_quad(
                                    fill(bar(x0, w * v), rgb(TEXT())).corner_radii(px(1.5)),
                                );
                                let knob = Bounds::new(
                                    point(px(x0 + w * v - 5.0), px(mid - 5.0)),
                                    size(px(10.0), px(10.0)),
                                );
                                window.paint_quad(fill(knob, rgb(TEXT())).corner_radii(px(5.0)));
                            },
                        )
                        .size_full(),
                    ),
            )
    }

    /// A transient message centered in the window, above the player when open.
    fn toast(&self) -> Option<impl IntoElement> {
        if self.status.is_empty() {
            return None;
        }
        Some(
            div()
                .absolute()
                .bottom(px(16.0))
                .left_0()
                .right_0()
                .px(px(PAGE_X))
                .flex()
                .justify_center()
                .child(
                    div()
                        .min_w_0()
                        .max_w(px(560.0))
                        .px_3()
                        .py_2()
                        .rounded(px(6.0))
                        .bg(rgb(ACCENT()))
                        .text_color(rgb(ON_ACCENT()))
                        .text_xs()
                        .text_center()
                        .shadow_md()
                        .child(self.status.clone()),
                ),
        )
    }

    /// The settings page: its parts on the left, the chosen part on the right.
    fn settings_page(&self, section: Section, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let mut nav = div()
            .w(px(210.0))
            .flex_none()
            .h_full()
            .pt(px(14.0))
            .border_r_1()
            .border_color(rgb(BORDER()))
            .flex()
            .flex_col()
            .gap(px(2.0));
        for s in Section::ALL {
            nav = nav.child(
                div()
                    .id(("section", s as usize))
                    .mx_2()
                    .px_3()
                    .h(px(30.0))
                    .rounded(px(4.0))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .when(s == section, |d| {
                        d.bg(rgba(ACCENT_SOFT())).font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(s != section, |d| {
                        d.text_color(rgb(DIM()))
                            .hover(|h| h.bg(rgb(ROW_HOVER())).text_color(rgb(TEXT())))
                    })
                    .child(section_name(lang, s))
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.open_settings(s, cx)),
                    ),
            );
        }
        let body = match section {
            Section::General => self.settings_general(cx).into_any_element(),
            Section::Library => self.settings_library(cx).into_any_element(),
            Section::Project => self.settings_project(cx).into_any_element(),
            Section::Model => self.settings_model(cx).into_any_element(),
            Section::Shortcuts => self.settings_shortcuts().into_any_element(),
            Section::About => self.about().into_any_element(),
        };
        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                self.window_bar("settings-bar", cx)
                    .child(
                        icon_button("settings-back", "back", TEXT()).on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.settings = None;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top_0()
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(if section == Section::About {
                                t(lang, "about")
                            } else {
                                t(lang, "settings")
                            }),
                    ),
            )
            .child(
                div().flex_1().flex().overflow_hidden().child(nav).child(
                    div()
                        .id("settings-body")
                        .flex_1()
                        .overflow_y_scroll()
                        .px_8()
                        .py_6()
                        .child(div().max_w(px(680.0)).flex().flex_col().gap_6().child(body)),
                ),
            )
    }

    fn settings_general(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let mut themes = segments();
        for th in ThemePref::ALL {
            let name = match th {
                ThemePref::System => t(lang, "theme_system"),
                ThemePref::Light => t(lang, "theme_light"),
                ThemePref::Dark => t(lang, "theme_dark"),
            };
            themes = themes.child(
                segment(("theme", th as usize), name, th == self.theme)
                    .px_4()
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.set_theme(th, cx)),
                    ),
            );
        }
        let mut langs = segments();
        for l in Lang::ALL {
            langs = langs.child(
                segment(("lang", l as usize), l.native_name(), l == lang)
                    .px_4()
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_lang(l, cx))),
            );
        }
        let compact = self.compact;
        let sizes = segments()
            .child(
                segment("size-normal", t(lang, "list_normal"), !compact)
                    .px_4()
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.set_compact(false, cx)),
                    ),
            )
            .child(
                segment("size-compact", t(lang, "list_compact"), compact)
                    .px_4()
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.set_compact(true, cx)),
                    ),
            );
        let autoplay = self.autoplay;
        let autoplay = switch("autoplay", autoplay).on_click(
            cx.listener(move |this, _: &ClickEvent, _, cx| this.set_autoplay(!autoplay, cx)),
        );
        let flat = flats();
        let notation = segments()
            .child(
                segment("set-sharp", t(lang, "sharps"), !flat)
                    .px_4()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.set_flats(false, cx))),
            )
            .child(
                segment("set-flat", t(lang, "flats"), flat)
                    .px_4()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.set_flats(true, cx))),
            );
        let updates = div()
            .flex()
            .items_center()
            .gap_3()
            .child(div().text_xs().text_color(rgb(DIM())).child(format!(
                "{} {}",
                t(lang, "version"),
                env!("CARGO_PKG_VERSION")
            )))
            .child(
                button("check-updates", t(lang, "check_now")).on_click(cx.listener(
                    |this, _: &ClickEvent, window, cx| {
                        this.updates_action(&crate::CheckUpdates, window, cx)
                    },
                )),
            );
        div()
            .flex()
            .flex_col()
            .child(setting_block(
                t(lang, "theme"),
                t(lang, "theme_hint"),
                themes,
            ))
            .child(setting_block(
                t(lang, "language"),
                t(lang, "language_hint"),
                langs,
            ))
            .child(setting_block(
                t(lang, "list_size"),
                t(lang, "list_size_hint"),
                sizes,
            ))
            .child(setting_block(
                t(lang, "autoplay"),
                t(lang, "autoplay_hint"),
                autoplay,
            ))
            .child(setting_block(
                t(lang, "key_names"),
                t(lang, "key_names_hint"),
                notation,
            ))
            .child(setting_block(t(lang, "updates"), "", updates))
    }

    /// How fast the analysis runs, whether it waits for the charger, and
    /// what the app keeps on disk.
    fn settings_analysis(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let fast = self.analysis_fast;
        let pace =
            segments()
                .child(
                    segment("pace-light", t(lang, "pace_light"), !fast)
                        .px_4()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.set_analysis_fast(false, cx)
                        })),
                )
                .child(
                    segment("pace-fast", t(lang, "pace_fast"), fast)
                        .px_4()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.set_analysis_fast(true, cx)
                        })),
                );
        let battery = self.battery_pause;
        let battery = switch("battery", battery).on_click(
            cx.listener(move |this, _: &ClickEvent, _, cx| this.set_battery_pause(!battery, cx)),
        );
        let sizes = match self.disk {
            Some((data, model)) => div()
                .flex()
                .flex_col()
                .gap_1()
                .text_xs()
                .child(
                    div()
                        .flex()
                        .gap_6()
                        .child(
                            div()
                                .w(px(200.0))
                                .text_color(rgb(DIM()))
                                .child(t(lang, "disk_data")),
                        )
                        .child(size_text(lang, data)),
                )
                .child(
                    div()
                        .flex()
                        .gap_6()
                        .child(
                            div()
                                .w(px(200.0))
                                .text_color(rgb(DIM()))
                                .child(t(lang, "ai_model")),
                        )
                        .child(size_text(lang, model)),
                ),
            None => div()
                .text_xs()
                .text_color(rgb(DIM()))
                .child(t(lang, "measuring")),
        };
        div()
            .flex()
            .flex_col()
            .child(setting_block(t(lang, "pace"), t(lang, "pace_hint"), pace))
            .child(setting_block(t(lang, "battery_pause"), "", battery))
            .child(setting_wide(
                t(lang, "disk_space"),
                t(lang, "disk_hint"),
                sizes,
            ))
    }

    fn settings_library(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let cell = |w: Option<f32>| {
            let d = div().whitespace_nowrap().overflow_hidden().text_ellipsis();
            match w {
                Some(w) => d.flex_none().w(px(w)),
                None => d.flex_1(),
            }
        };
        let mut table = div()
            .flex()
            .flex_col()
            .rounded(px(4.0))
            .border_1()
            .border_color(rgb(BORDER()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .h(px(30.0))
                    .text_xs()
                    .text_color(rgb(FAINT()))
                    .bg(rgb(PANEL()))
                    .child(cell(None).child(t(lang, "col_path")))
                    .child(cell(Some(80.0)).child(t(lang, "col_samples")))
                    .child(cell(Some(100.0)).child(t(lang, "col_state")))
                    .child(cell(Some(60.0))),
            );
        for r in &self.roots {
            let rid = r.id;
            table = table.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .h(px(40.0))
                    .border_t_1()
                    .border_color(rgb(BORDER()))
                    .text_xs()
                    .child(
                        cell(None).child(
                            div()
                                .flex()
                                .flex_col()
                                .overflow_hidden()
                                .child(div().text_sm().child(r.name.clone()))
                                .child(
                                    div()
                                        .text_color(rgb(FAINT()))
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(r.path.display().to_string()),
                                ),
                        ),
                    )
                    .child(cell(Some(80.0)).child(num(lang, r.files)))
                    .child(
                        cell(Some(100.0))
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_none()
                                    .size(px(6.0))
                                    .rounded_full()
                                    .bg(rgb(if r.online { AI() } else { FAINT() })),
                            )
                            .child(if r.online {
                                t(lang, "connected")
                            } else {
                                t(lang, "disconnected")
                            }),
                    )
                    .child(
                        cell(Some(60.0)).child(
                            div()
                                .id(("rm-root", rid as u64))
                                .text_color(rgb(DIM()))
                                .cursor_pointer()
                                .hover(|s| s.text_color(rgb(TEXT())).underline())
                                .child(t(lang, "remove"))
                                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    this.confirm_remove_root(rid, window, cx)
                                })),
                        ),
                    ),
            );
        }
        let actions = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(
                primary("add-folder-2", format!("+ {}", t(lang, "add_folder")))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.add_folder(cx))),
            )
            .child(
                button("rescan", t(lang, "rescan_all")).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        if let Some(e) = &this.engine {
                            e.scan_all();
                        }
                        cx.notify();
                    },
                )),
            )
            .child(
                button("purge", t(lang, "clean_missing"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.purge_missing(cx))),
            );
        let mut colls = div().flex().flex_col();
        for c in &self.collections {
            let cid = c.id;
            colls = colls.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .h(px(34.0))
                    .border_b_1()
                    .border_color(rgb(BORDER()))
                    .child(icon("collection", 14.0, DIM()))
                    .child(div().flex_1().child(c.name.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(FAINT()))
                            .child(count(lang, c.files, "sample", "samples")),
                    )
                    .child(
                        icon_button(("rm-coll", cid as u64), "close", DIM()).on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| this.delete_collection(cid, cx),
                        )),
                    ),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(setting_wide(
                t(lang, "folders"),
                t(lang, "library_hint"),
                div().flex().flex_col().gap_3().child(table).child(actions),
            ))
            .when(!self.collections.is_empty(), |d| {
                d.child(setting_wide(t(lang, "collections"), "", colls))
            })
            .child(self.settings_analysis(cx))
    }

    fn settings_project(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let mut keys = div().flex().flex_wrap().gap_1().child(
            chip("pk-none", t(lang, "none"), self.project_key.is_none()).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| this.set_project_key(None, cx)),
            ),
        );
        for n in 0..12u8 {
            let on = self.project_key.is_some_and(|k| k.0 == n);
            keys = keys.child(
                chip(("pk", n as usize), note_label(n), on).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        let minor = this.project_key.is_none_or(|k| k.1);
                        this.set_project_key(Some((n, minor)), cx)
                    },
                )),
            );
        }
        let minor = self.project_key.is_none_or(|k| k.1);
        let modes = segments()
            .w(px(200.0))
            .child(
                segment("pk-major", t(lang, "major"), !minor).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        if let Some((n, _)) = this.project_key {
                            this.set_project_key(Some((n, false)), cx)
                        }
                    },
                )),
            )
            .child(
                segment("pk-minor", t(lang, "minor"), minor).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        if let Some((n, _)) = this.project_key {
                            this.set_project_key(Some((n, true)), cx)
                        }
                    },
                )),
            );
        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(DIM()))
                    .child(t(lang, "project_hint")),
            )
            .child(setting_block(
                t(lang, "project_bpm"),
                "",
                div()
                    .w(px(120.0))
                    .h(px(30.0))
                    .px_2()
                    .flex()
                    .items_center()
                    .rounded(px(4.0))
                    .bg(rgb(FIELD()))
                    .border_1()
                    .border_color(rgb(BORDER()))
                    .child(self.bpm_input.clone()),
            ))
            .child(setting_block(
                t(lang, "project_key"),
                "",
                div().flex().flex_col().gap_2().child(keys).child(modes),
            ))
            .child(
                toggle_row("match-2", t(lang, "match_project"), self.match_project).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_match_project(cx)),
                ),
            )
    }

    fn settings_model(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let s = self.stats;
        let downloading = matches!(self.model, ModelState::Downloading(..))
            || matches!(self.text_model, Some(TextModel::Downloading(..)));
        let stopped = !downloading
            && (matches!(self.model, ModelState::DownloadStopped(..))
                || matches!(self.text_model, Some(TextModel::Stopped(..))));
        let failed = matches!(self.model, ModelState::DownloadFailed(_))
            || matches!(self.text_model, Some(TextModel::Failed(_)));
        let (model_text, color) = match &self.model {
            ModelState::Missing => (t(lang, "models_missing").to_string(), DIM()),
            ModelState::Downloading(done, total) => (download_text(lang, *done, *total), DIM()),
            ModelState::DownloadStopped(done, total) => {
                (download_line(lang, "models_stopped", *done, *total), DIM())
            }
            ModelState::DownloadFailed(e) => (
                format!("{}: {e}", t(lang, "models_download_failed")),
                USER(),
            ),
            ModelState::Loading => (t(lang, "models_loading").to_string(), DIM()),
            ModelState::Ready => (t(lang, "models_ready").to_string(), AI()),
            ModelState::Failed(e) => (format!("{}: {e}", t(lang, "models_failed")), USER()),
        };
        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(DIM()))
                    .child(t(lang, "model_hint")),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_color(rgb(color)).child(model_text))
                    .when(self.model == ModelState::Ready, |d| {
                        d.child(div().text_xs().text_color(rgb(DIM())).child(format!(
                            "{}: {} / {}",
                            t(lang, "heard_by_ai"),
                            num(lang, s.embedded),
                            num(lang, s.files)
                        )))
                    })
                    .when_some(self.text_model.as_ref(), |d, text| {
                        let line = match text {
                            TextModel::Downloading(done, total) => {
                                download_line(lang, "text_downloading", *done, *total)
                            }
                            TextModel::Stopped(done, total) => {
                                download_line(lang, "text_stopped", *done, *total)
                            }
                            TextModel::Failed(e) => format!("{}: {e}", t(lang, "text_failed")),
                            TextModel::Ready => t(lang, "text_ready").to_string(),
                        };
                        d.child(div().text_xs().text_color(rgb(DIM())).child(line))
                    })
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(FAINT()))
                            .child(self.models_dir().display().to_string()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(button("choose-models", t(lang, "choose_models")).on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.choose_models(cx)),
                    ))
                    .when(downloading, |d| {
                        d.child(
                            button("stop-model", t(lang, "models_stop")).on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    if let Some(e) = &this.engine {
                                        e.stop_download();
                                    }
                                    cx.notify();
                                },
                            )),
                        )
                    })
                    .when(stopped, |d| {
                        d.child(button("go-on-model", t(lang, "models_continue")).on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                if let Some(e) = &this.engine {
                                    e.reload_model();
                                }
                                cx.notify();
                            }),
                        ))
                    })
                    .when(failed, |d| {
                        d.child(button("retry-model", t(lang, "models_retry")).on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                if let Some(e) = &this.engine {
                                    e.reload_model();
                                }
                                cx.notify();
                            }),
                        ))
                    }),
            )
    }

    fn settings_shortcuts(&self) -> impl IntoElement {
        let lang = self.lang;
        let cmd = if cfg!(target_os = "macos") {
            "⌘ F"
        } else {
            "Ctrl F"
        };
        let pick = if cfg!(target_os = "macos") {
            "⇧ / ⌘"
        } else {
            "Shift / Ctrl"
        };
        let rows: [(&str, &str); 10] = [
            ("↑ ↓", t(lang, "sc_move")),
            ("PgUp PgDn", t(lang, "sc_page")),
            ("Home End", t(lang, "sc_ends")),
            (t(lang, "space"), t(lang, "sc_play")),
            ("← →", t(lang, "sc_seek")),
            ("F", t(lang, "sc_fav")),
            ("S", t(lang, "sc_similar")),
            (pick, t(lang, "sc_pick")),
            (cmd, t(lang, "sc_search")),
            ("Esc", t(lang, "sc_escape")),
        ];
        let mut list = div().flex().flex_col();
        for (keys, what) in rows {
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .h(px(38.0))
                    .border_b_1()
                    .border_color(rgb(BORDER()))
                    .child(div().flex_1().child(what))
                    .child(
                        div()
                            .px_2()
                            .py(px(2.0))
                            .rounded(px(3.0))
                            .bg(rgb(FIELD()))
                            .border_1()
                            .border_color(rgb(BORDER()))
                            .text_xs()
                            .child(keys),
                    ),
            );
        }
        list
    }

    fn about(&self) -> impl IntoElement {
        let lang = self.lang;
        const REPO: &str = "https://github.com/muchhugo/soundcrate";
        // Three columns of fixed width, so every row lines up.
        let credit = |name: &'static str, by: &'static str, license: &'static str| {
            div()
                .flex()
                .items_center()
                .gap_4()
                .h(px(36.0))
                .border_b_1()
                .border_color(rgb(BORDER()))
                .text_sm()
                .child(div().w(px(160.0)).flex_none().child(name))
                .child(div().flex_1().min_w_0().text_color(rgb(DIM())).child(by))
                .child(
                    div()
                        .w(px(96.0))
                        .flex_none()
                        .flex()
                        .justify_end()
                        .text_xs()
                        .text_color(rgb(DIM()))
                        .child(license),
                )
        };
        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(img(LOGO.clone()).size(px(64.0)).flex_none())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(26.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child("Soundcrate"),
                            )
                            .child(div().text_sm().text_color(rgb(DIM())).child(format!(
                                "{} {}",
                                t(lang, "version"),
                                env!("CARGO_PKG_VERSION")
                            ))),
                    ),
            )
            .child(div().text_sm().child(t(lang, "about_text")))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        primary("about-github", t(lang, "see_on_github"))
                            .on_click(|_, _, cx| cx.open_url(REPO)),
                    )
                    .child(
                        button("about-update", t(lang, "check_updates"))
                            .on_click(|_, _, cx| cx.open_url(&format!("{REPO}/releases/latest"))),
                    )
                    .child(
                        button("about-issue", t(lang, "report_problem"))
                            .on_click(|_, _, cx| cx.open_url(&format!("{REPO}/issues/new/choose"))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .pb(px(6.0))
                            .border_b_1()
                            .border_color(rgb(BORDER()))
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(DIM()))
                            .child(t(lang, "credits")),
                    )
                    .child(credit("CLAP", "LAION", "Apache-2.0"))
                    .child(credit("GPUI", "Zed Industries", "Apache-2.0"))
                    .child(credit("ONNX Runtime", "Microsoft", "MIT"))
                    .child(credit("IBM Plex Sans", "IBM", "OFL-1.1"))
                    .child(credit("Unbounded", "NaN.xyz", "OFL-1.1")),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(FAINT()))
                    .child(format!("© 2026 Hugo Masuk · {}", t(lang, "license"))),
            )
    }
}

impl Render for Browser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        set_dark(match self.theme {
            ThemePref::Dark => true,
            ThemePref::Light => false,
            ThemePref::System => matches!(
                window.appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        });
        self.narrow = window.viewport_size().width < px(NARROW_W);
        self.fullscreen = window.is_fullscreen();
        let packs_page = self.place == Place::Packs && matches!(self.mode, Mode::Normal);
        let no_library = self.roots.is_empty();
        let body = if no_library {
            self.empty(cx).into_any_element()
        } else if packs_page {
            let width = f32::from(window.viewport_size().width) - 220.0;
            self.packs_grid(width, cx).into_any_element()
        } else if self.rows.is_empty() {
            self.empty(cx).into_any_element()
        } else {
            self.list(cx).into_any_element()
        };
        let show_list = !no_library && !packs_page && !self.rows.is_empty();
        let page = div()
            .relative()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .when(!no_library, |d| {
                d.child(self.page_header(packs_page, cx))
                    .children(self.mode_banner(cx))
                    .when(!packs_page, |d| d.child(self.toolbar(cx)))
            })
            .when(show_list, |d| d.child(self.list_header(cx)))
            .child(body);
        let center = div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(page);
        div()
            .id("browser")
            .key_context("Browser")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG()))
            .font_family(UI_FONT)
            .text_color(rgb(TEXT()))
            .text_sm()
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::play_pause))
            .on_action(cx.listener(Self::seek_back))
            .on_action(cx.listener(Self::seek_forward))
            .on_action(cx.listener(Self::page_up))
            .on_action(cx.listener(Self::page_down))
            .on_action(cx.listener(Self::first))
            .on_action(cx.listener(Self::last))
            .on_action(cx.listener(Self::favorite_action))
            .on_action(cx.listener(Self::similar_action))
            .on_action(cx.listener(Self::focus_search))
            .on_action(cx.listener(Self::escape))
            .on_action(cx.listener(Self::about_action))
            .on_action(cx.listener(Self::settings_action))
            .on_action(cx.listener(Self::updates_action))
            .on_action(cx.listener(Self::add_folder_action))
            .on_action(cx.listener(Self::new_collection_action))
            .on_action(cx.listener(Self::reveal_action))
            .on_action(cx.listener(Self::copy_path_action))
            .on_action(cx.listener(Self::sounds_action))
            .on_action(cx.listener(Self::packs_action))
            .on_action(cx.listener(Self::favorites_action))
            .on_action(cx.listener(Self::theme_system))
            .on_action(cx.listener(Self::theme_light))
            .on_action(cx.listener(Self::theme_dark))
            .on_action(cx.listener(Self::lang_pt))
            .on_action(cx.listener(Self::lang_en))
            .on_action(cx.listener(Self::lang_es))
            .on_action(cx.listener(Self::volume_up))
            .on_action(cx.listener(Self::volume_down))
            .on_mouse_move(cx.listener(Self::mouse_moved))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.press = None;
                    this.window_drag = false;
                    this.wave_up(cx);
                }),
            )
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| this.dropped(paths, cx)))
            .map(|d| match self.settings {
                // Settings take the whole window, under their own bar.
                Some(section) => d.child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .overflow_hidden()
                        .child(self.settings_page(section, cx))
                        .children(self.toast()),
                ),
                None => d.child(self.top_bar(cx)).child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .overflow_hidden()
                        .child(self.sidebar(cx))
                        .child(center)
                        .children(self.toast()),
                ),
            })
            .children(self.player_panel(cx))
    }
}

fn download_text(lang: Lang, done: u64, total: u64) -> String {
    download_line(lang, "models_downloading", done, total)
}

/// "<what> 40% (112 / 280 MB)", or "<what>…" before the size is known.
fn download_line(lang: Lang, what: &str, done: u64, total: u64) -> String {
    const MB: u64 = 1_000_000;
    if total == 0 {
        return format!("{}…", t(lang, what));
    }
    format!(
        "{} {}% ({} / {} MB)",
        t(lang, what),
        done * 100 / total,
        done / MB,
        total / MB
    )
}

#[cfg(test)]
mod format_tests {
    use super::*;

    #[test]
    fn times_read_the_way_each_language_writes_them() {
        assert_eq!(duration_text(Lang::Pt, Some(5.6)), "5,6 s");
        assert_eq!(duration_text(Lang::Es, Some(0.4)), "0,4 s");
        assert_eq!(duration_text(Lang::En, Some(5.6)), "5.6 s");
        assert_eq!(duration_text(Lang::Pt, Some(75.0)), "1:15");
        // A short sound shows tenths in the player, a long one minutes.
        assert_eq!(clock(Lang::Pt, 0.0, 0.4), "0,0 s");
        assert_eq!(clock(Lang::Pt, 0.4, 0.4), "0,4 s");
        assert_eq!(clock(Lang::En, 75.0, 120.0), "1:15");
    }

    #[test]
    fn pack_cards_fill_the_line() {
        let room = 1000.0;
        let cols = (room / PACK_CARD_W).floor() as usize;
        let w = pack_card_width(room, cols);
        // The cards and the gaps between them take the whole line.
        let used = cols as f32 * w + PACK_GAP * (cols as f32 - 1.0);
        assert!((used - room).abs() < 0.5, "{used}");
    }
}
