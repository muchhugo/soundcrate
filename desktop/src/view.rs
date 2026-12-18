//! How the browser looks: the side bar, the pages (sounds, packs, one pack),
//! the filter panel, the player at the bottom, the status line and settings.

use std::sync::{Arc, LazyLock};

use gpui::{
    AnyElement, Bounds, ClickEvent, Context, Div, ElementId, Entity, ExternalPaths, FontWeight,
    Image, ImageFormat, MouseButton, MouseDownEvent, Render, SharedString, Stateful, Svg, Window,
    canvas, deferred, div, fill, img, point, prelude::*, px, rgb, rgba, size, svg, uniform_list,
};

/// The app icon, small, for the side bar.
static LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../../assets/icons/soundcrate-64.png").to_vec(),
    ))
});

use soundcrate_core::db::{Query, Row, Sort, Source};
use soundcrate_core::tags::Kind;

use crate::covers;
use crate::engine::ModelState;
use crate::fonts::UI_FONT;
use crate::i18n::{Lang, label, num, t};
use crate::text_input::TextInput;
use crate::theme::*;
use crate::{Browser, Mode, Place, Section, flats, key_label, note_label};

/// Height of a row in the sample list.
const ROW_H: f32 = 52.0;
/// Width of the short waveform in each row.
const MINI_WAVE_W: f32 = 150.0;
/// Below this window width the filters open over the list.
const NARROW_W: f32 = 1180.0;
/// Space between the window's edge and the page.
const PAGE_X: f32 = 24.0;
/// Width of a pack's cover card, with the gap after it.
const PACK_CARD_W: f32 = 192.0;

/// BPM ranges the filter panel offers as shortcuts.
const BPMS: [(f32, f32); 4] = [(60.0, 90.0), (90.0, 110.0), (110.0, 130.0), (130.0, 150.0)];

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

/// A filter in use: its id, what it shows, and how to take it off.
type ActiveFilter = (&'static str, String, fn(&mut Query));

/// "1 sample", "3 samples": the word follows the number.
fn count(lang: Lang, n: i64, one: &str, many: &str) -> String {
    let word = t(lang, if n == 1 { one } else { many });
    format!("{n} {}", word.to_lowercase())
}

fn chip(id: impl Into<ElementId>, text: impl Into<SharedString>, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .px_2()
        .py(px(3.0))
        .rounded(px(3.0))
        .text_xs()
        .cursor_pointer()
        .when(on, |d| d.bg(rgb(ACCENT)).text_color(rgb(ON_ACCENT)))
        .when(!on, |d| {
            d.bg(rgb(BUTTON))
                .text_color(rgb(TEXT))
                .hover(|s| s.bg(rgb(BUTTON_HOVER)))
        })
        .child(text.into())
}

fn base_button(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.0))
        .px_3()
        .h(px(28.0))
        .rounded(px(4.0))
        .text_xs()
        .cursor_pointer()
}

fn button(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    base_button(id)
        .bg(rgb(BUTTON))
        .text_color(rgb(TEXT))
        .hover(|s| s.bg(rgb(BUTTON_HOVER)))
        .child(text.into())
}

fn primary(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    base_button(id)
        .bg(rgb(ACCENT))
        .text_color(rgb(ON_ACCENT))
        .hover(|s| s.bg(rgb(ACCENT_HOVER)))
        .child(text.into())
}

/// A button with an icon before its words, lit up when `on`.
fn icon_text_button(
    id: impl Into<ElementId>,
    name: &'static str,
    text: impl Into<SharedString>,
    on: bool,
) -> Stateful<Div> {
    base_button(id)
        .when(on, |d| d.bg(rgb(ACCENT)).text_color(rgb(ON_ACCENT)))
        .when(!on, |d| {
            d.bg(rgb(BUTTON))
                .text_color(rgb(TEXT))
                .hover(|s| s.bg(rgb(BUTTON_HOVER)))
        })
        .child(icon(name, 14.0, if on { ON_ACCENT } else { DIM }))
        .child(text.into())
}

fn icon_button(id: impl Into<ElementId>, name: &'static str, color: u32) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .size(px(30.0))
        .rounded(px(4.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(BUTTON_HOVER)))
        .child(icon(name, 16.0, color))
}

fn heading(text: &'static str) -> Div {
    div()
        .px_4()
        .pt_5()
        .pb_1()
        .text_xs()
        .text_color(rgb(FAINT))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.to_uppercase())
}

/// A side bar heading with a small + at its end.
fn heading_with_add(text: &'static str, id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .group(id)
        .flex()
        .items_center()
        .pl_4()
        .pr(px(14.0))
        .pt_5()
        .pb_1()
        .cursor_pointer()
        .child(
            div()
                .flex_1()
                .text_xs()
                .text_color(rgb(FAINT))
                .font_weight(FontWeight::SEMIBOLD)
                .child(text.to_uppercase()),
        )
        .child(
            div()
                .size(px(18.0))
                .rounded(px(3.0))
                .flex()
                .items_center()
                .justify_center()
                .group_hover(id, |s| s.bg(rgb(BUTTON_HOVER)))
                .child(icon("plus", 12.0, DIM)),
        )
}

fn side_item(
    id: impl Into<ElementId>,
    name: &'static str,
    text: impl Into<SharedString>,
    count: Option<i64>,
    on: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .mx_2()
        .px_2()
        .h(px(30.0))
        .rounded(px(4.0))
        .flex()
        .items_center()
        .gap_2()
        .cursor_pointer()
        .when(on, |d| d.bg(rgba(ACCENT_SOFT)))
        .when(!on, |d| d.hover(|s| s.bg(rgb(ROW_HOVER))))
        .child(icon(name, 15.0, if on { ACCENT } else { DIM }))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(text.into()),
        )
        .when_some(count, |d, c| {
            d.child(div().text_xs().text_color(rgb(FAINT)).child(c.to_string()))
        })
}

/// A filter that is on, shown above the list with a way to take it off.
fn filter_tag(id: impl Into<ElementId>, text: String) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .gap_1()
        .pl_2()
        .pr(px(6.0))
        .py(px(3.0))
        .rounded(px(3.0))
        .bg(rgba(ACCENT_SOFT))
        .text_xs()
        .cursor_pointer()
        .hover(|s| s.bg(rgba(SECTION)))
        .child(text)
        .child(icon("close", 10.0, DIM))
}

/// One part of a row of buttons where one is chosen.
fn segment(id: impl Into<ElementId>, text: impl Into<SharedString>, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex_1()
        .h(px(26.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.0))
        .text_xs()
        .cursor_pointer()
        .when(on, |d| d.bg(rgb(BUTTON_HOVER)).text_color(rgb(TEXT)))
        .when(!on, |d| {
            d.text_color(rgb(DIM)).hover(|s| s.text_color(rgb(TEXT)))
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
        .rounded(px(3.0))
        .text_xs()
        .cursor_pointer()
        .when(on, |d| d.bg(rgb(BUTTON_HOVER)).text_color(rgb(TEXT)))
        .when(!on, |d| {
            d.text_color(rgb(DIM)).hover(|s| s.text_color(rgb(TEXT)))
        })
        .child(div().whitespace_nowrap().child(text))
        .when_some(n, |d, n| {
            d.child(
                div()
                    .whitespace_nowrap()
                    .text_size(px(11.0))
                    .text_color(rgb(if on { DIM } else { FAINT }))
                    .child(n),
            )
        })
}

fn segments() -> Div {
    div()
        .flex()
        .gap(px(2.0))
        .p(px(2.0))
        .rounded(px(4.0))
        .bg(rgb(FIELD))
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
        .text_color(rgb(if on { TEXT } else { DIM }))
        .hover(|s| s.text_color(rgb(TEXT)))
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
                    d.bg(rgb(ACCENT))
                        .border_color(rgb(ACCENT))
                        .child(icon("check", 11.0, ON_ACCENT))
                })
                .when(!on, |d| d.border_color(rgb(FAINT))),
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

/// A setting's title, a line on what it does, and its controls.
fn setting_block(title: &'static str, hint: &'static str, body: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .when(!hint.is_empty(), |d| {
            d.child(div().text_xs().text_color(rgb(DIM)).child(hint))
        })
        .child(div().pt_1().child(body))
}

fn panel_title(text: &'static str) -> Div {
    div()
        .text_xs()
        .text_color(rgb(FAINT))
        .font_weight(FontWeight::SEMIBOLD)
        .pb(px(6.0))
        .child(text.to_uppercase())
}

fn source_text(lang: Lang, src: Option<Source>, conf: Option<f32>) -> String {
    match src {
        Some(Source::Name) => t(lang, "src_name").into(),
        Some(Source::User) => t(lang, "src_user").into(),
        Some(Source::Dsp) => t(lang, "src_dsp").into(),
        Some(Source::Ai) => match conf {
            Some(c) => format!("{} {:.0}%", t(lang, "src_ai"), c * 100.0),
            None => t(lang, "src_ai").into(),
        },
        None => String::new(),
    }
}

fn duration_text(secs: Option<f32>) -> String {
    match secs {
        Some(s) if s >= 60.0 => format!("{}:{:02}", (s / 60.0) as u32, (s % 60.0) as u32),
        Some(s) if s >= 10.0 => format!("{s:.0} s"),
        Some(s) => format!("{s:.1} s"),
        None => String::new(),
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
        let (bg, fg) = COVERS[covers::color_index(pack, COVERS.len())];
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

    fn top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_4()
            .h(px(56.0))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(
                icon_button(
                    "back",
                    "back",
                    if self.back.is_empty() { FAINT } else { TEXT },
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.go_back(cx))),
            )
            .child(
                icon_button(
                    "forward",
                    "forward",
                    if self.forward.is_empty() { FAINT } else { TEXT },
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.go_forward(cx))),
            )
            .child(
                div()
                    .flex_1()
                    .max_w(px(560.0))
                    .h(px(34.0))
                    .px_3()
                    .rounded(px(4.0))
                    .bg(rgb(FIELD))
                    .border_1()
                    .border_color(if self.phrase_mode {
                        rgb(AI)
                    } else {
                        rgb(BORDER)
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
                        if self.phrase_mode { AI } else { FAINT },
                    ))
                    .child(div().flex_1().child(self.search.clone())),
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
            .child(div().flex_1())
            .child(
                icon_button("settings", "settings", DIM).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        if this.settings.is_some() {
                            this.settings = None;
                            cx.notify();
                        } else {
                            this.open_settings(Section::General, cx);
                        }
                    },
                )),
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
                    Some(self.total_files()),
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
                    Some(self.packs.len() as i64),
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
                    Some(c.files),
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
                    .bg(rgb(FIELD))
                    .border_1()
                    .border_color(rgb(ACCENT))
                    .child(input.clone()),
            );
        } else if self.collections.is_empty() {
            list = list.child(
                div()
                    .px_4()
                    .py_1()
                    .text_xs()
                    .text_color(rgb(FAINT))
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
                    Some(r.files),
                    here(Place::Root(id)),
                )
                .when(!r.online, |d| d.text_color(rgb(FAINT)))
                .child(
                    div()
                        .flex_none()
                        .size(px(6.0))
                        .rounded_full()
                        .bg(rgb(if r.online { AI } else { FAINT })),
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
            .bg(rgb(PANEL))
            .border_r_1()
            .border_color(rgb(BORDER))
            .text_sm()
            .child(
                div()
                    .h(px(56.0))
                    .flex_none()
                    .px_4()
                    .flex()
                    .items_center()
                    .gap_2()
                    .font_weight(FontWeight::BOLD)
                    .text_base()
                    .child(img(LOGO.clone()).size(px(24.0)).flex_none())
                    .child("Soundcrate"),
            )
            .child(list)
            .children(self.progress_card(cx))
            .child(
                div()
                    .flex_none()
                    .py_2()
                    .border_t_1()
                    .border_color(rgb(BORDER))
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
        let download = match self.model {
            ModelState::Downloading(done, total) => Some(download_text(lang, done, total)),
            _ => None,
        };
        let working = reading.is_some()
            || download.is_some()
            || (s.files > 0 && (s.analyzed < s.files || (ai && s.embedded < s.files)));
        let paused = self.paused();
        if !working && !paused {
            return None;
        }
        let bar = |title: &'static str, done: i64, total: i64| {
            let frac = if total > 0 {
                (done as f32 / total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .flex()
                        .text_xs()
                        .child(div().flex_1().text_color(rgb(DIM)).child(title))
                        .child(format!("{} / {}", num(lang, done), num(lang, total))),
                )
                .child(
                    div().h(px(4.0)).rounded(px(2.0)).bg(rgb(FIELD)).child(
                        div()
                            .h_full()
                            .w(gpui::relative(frac))
                            .rounded(px(2.0))
                            .bg(rgb(ACCENT)),
                    ),
                )
        };
        let reading_name = self
            .scanning
            .and_then(|(id, _)| self.roots.iter().find(|r| r.id == id))
            .map(|r| r.name.clone());
        Some(
            div()
                .flex_none()
                .mx_2()
                .mb_2()
                .p_3()
                .rounded(px(4.0))
                .bg(rgb(BG))
                .border_1()
                .border_color(rgb(BORDER))
                .flex()
                .flex_col()
                .gap_2()
                .when_some(reading, |d, found| {
                    d.child(
                        div()
                            .text_xs()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(match &reading_name {
                                        Some(n) => format!("{} {n}", t(lang, "reading")),
                                        None => t(lang, "looking").to_string(),
                                    }),
                            )
                            .child(div().text_color(rgb(DIM)).child(format!(
                                "{} {}",
                                num(lang, found as i64),
                                t(lang, "found")
                            ))),
                    )
                })
                .child(bar(t(lang, "analyzed"), s.analyzed, s.files))
                .when_some(download, |d, text| {
                    d.child(div().text_xs().text_color(rgb(DIM)).child(text))
                })
                .when(ai, |d| {
                    d.child(bar(t(lang, "heard_by_ai"), s.embedded, s.files))
                })
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(FAINT))
                        .child(t(lang, "usable_now")),
                )
                .child(
                    div().flex().child(
                        button(
                            "pause",
                            if paused {
                                t(lang, "resume")
                            } else {
                                t(lang, "pause")
                            },
                        )
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_pause(cx))),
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

    /// The sort menu and the button that shows or hides the filters.
    fn list_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let n = self.filter_count();
        let q = &self.query;
        let sort_button = base_button("sort")
            .bg(rgb(BUTTON))
            .text_color(rgb(TEXT))
            .hover(|s| s.bg(rgb(BUTTON_HOVER)))
            .when(self.sort_menu, |d| d.bg(rgb(BUTTON_HOVER)))
            .child(
                div()
                    .text_color(rgb(DIM))
                    .child(format!("{}:", t(lang, "sort_by"))),
            )
            .child(sort_name(lang, q.sort))
            .when(q.sort != Sort::Random, |d| {
                d.child(icon(
                    if q.desc { "arrow-down" } else { "arrow-up" },
                    12.0,
                    DIM,
                ))
            })
            .child(icon("chevron", 12.0, DIM))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.sort_menu = !this.sort_menu;
                cx.notify();
            }));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .child(
                div()
                    .relative()
                    .child(sort_button)
                    .when(self.sort_menu, |d| d.child(self.sort_menu(cx))),
            )
            .child(
                icon_text_button(
                    "filters-toggle",
                    "filter",
                    if n > 0 {
                        format!("{} ({n})", t(lang, "filters"))
                    } else {
                        t(lang, "filters").to_string()
                    },
                    self.filters_shown(),
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    if this.narrow {
                        this.filter_overlay = !this.filter_overlay;
                    } else {
                        this.filter_panel = !this.filter_panel;
                    }
                    cx.notify();
                })),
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
                .hover(|s| s.bg(rgb(ROW_HOVER)))
                .child(div().flex_1().child(text))
                .when(on, |d| d.child(icon("check", 13.0, ACCENT)))
        };
        let mut menu = div()
            .id("sort-menu")
            .absolute()
            .top(px(32.0))
            .right_0()
            .w(px(200.0))
            .p_1()
            .rounded(px(4.0))
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(BORDER))
            .shadow_md()
            .occlude()
            .text_sm()
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.sort_menu = false;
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
                .child(div().my_1().h(px(1.0)).bg(rgb(BORDER)))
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

    fn filters_shown(&self) -> bool {
        if self.narrow {
            self.filter_overlay
        } else {
            self.filter_panel
        }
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
        let subtitle = if packs_page {
            count(lang, self.packs.len() as i64, "pack", "packs")
        } else {
            self.shown_of_total()
        };
        div()
            .flex()
            .flex_none()
            .items_end()
            .gap_4()
            .px(px(PAGE_X))
            .pt_5()
            .pb_3()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .overflow_hidden()
                    .child(
                        div()
                            .text_size(px(24.0))
                            .font_weight(FontWeight::BOLD)
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(self.page_title()),
                    )
                    .child(div().text_xs().text_color(rgb(DIM)).child(if packs_page {
                        format!("{subtitle} · {}", t(lang, "packs_hint"))
                    } else {
                        subtitle
                    })),
            )
            .when(!packs_page, |d| d.child(self.list_controls(cx)))
            .into_any_element()
    }

    fn pack_header(&self, root: i64, pack_dir: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let pack = self.open_pack_info();
        let mut facts = vec![self.shown_of_total()];
        if let Some(p) = pack {
            if p.loops > 0 {
                facts.push(count(lang, p.loops, "loop", "loops"));
            }
            if p.one_shots > 0 {
                facts.push(count(lang, p.one_shots, "one_shot", "one_shots"));
            }
        }
        let dir = pack.map(|p| p.dir.clone());
        let first = self.rows.first().map(|r| r.id);
        div()
            .flex()
            .flex_none()
            .items_end()
            .gap_5()
            .px(px(PAGE_X))
            .pt_5()
            .pb_4()
            .child(self.cover(root, pack_dir, 148.0))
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
                            .text_color(rgb(FAINT))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t(lang, "pack").to_uppercase()),
                    )
                    .child(
                        div()
                            .text_size(px(28.0))
                            .font_weight(FontWeight::BOLD)
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(self.page_title()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(DIM))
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
                                        .bg(rgb(ACCENT))
                                        .text_color(rgb(ON_ACCENT))
                                        .hover(|s| s.bg(rgb(ACCENT_HOVER)))
                                        .child(icon("play", 12.0, ON_ACCENT))
                                        .child(t(lang, "play"))
                                        .on_click(cx.listener(
                                            move |this, _: &ClickEvent, _, cx| {
                                                this.select(id, true, cx)
                                            },
                                        )),
                                )
                            })
                            .when_some(dir, |d, dir| {
                                d.child(
                                    icon_text_button(
                                        "pack-reveal",
                                        "folder",
                                        t(lang, "show_in_folder"),
                                        false,
                                    )
                                    .on_click(move |_, _, cx| cx.reveal_path(&dir)),
                                )
                            }),
                    ),
            )
            .child(self.list_controls(cx))
    }

    /// The filters that are on, each with a way to take it off.
    fn active_filters(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let lang = self.lang;
        let q = &self.query;
        let mut tags: Vec<ActiveFilter> = Vec::new();
        if let Some(k) = q.kind {
            let text = match k {
                Kind::Loop => t(lang, "loops"),
                Kind::OneShot => t(lang, "one_shots"),
            };
            tags.push(("f-kind", text.into(), |q| q.kind = None));
        }
        if let Some(i) = &q.instrument {
            tags.push(("f-inst", label(lang, i), |q| q.instrument = None));
        }
        if let Some(g) = &q.genre {
            tags.push(("f-genre", label(lang, g), |q| q.genre = None));
        }
        if q.bpm_min.is_some() || q.bpm_max.is_some() {
            let mut text = bpm_text(q.bpm_min, q.bpm_max);
            if q.bpm_half_double {
                text.push_str(" ×½ ×2");
            }
            tags.push(("f-bpm", text, |q| {
                q.bpm_min = None;
                q.bpm_max = None;
            }));
        }
        if let Some((tn, m)) = q.key {
            let mut text = key_label(tn, m);
            if q.compatible_keys {
                text = format!("{text} + {}", t(lang, "compatible").to_lowercase());
            }
            tags.push(("f-key", text, |q| q.key = None));
        }
        if tags.is_empty() {
            return None;
        }
        let mut row = div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap_1()
            .px(px(PAGE_X))
            .pb_3();
        for (id, text, clear) in tags {
            row = row.child(filter_tag(id, text).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    if id == "f-bpm" {
                        this.clear_bpm_inputs(cx);
                    }
                    this.update_query(cx, clear)
                },
            )));
        }
        Some(
            row.child(
                div()
                    .id("f-clear")
                    .px_2()
                    .text_xs()
                    .text_color(rgb(ACCENT))
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .child(t(lang, "clear_filters"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.clear_filters(cx))),
            ),
        )
    }

    fn filter_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let q = &self.query;
        let kind = q.kind;

        let kind_count = |k: Option<Kind>| -> Option<i64> {
            if self.kinds.is_empty() {
                return None;
            }
            Some(match k {
                None => self.total_files(),
                Some(k) => self
                    .kinds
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
                .bg(rgb(FIELD))
                .border_1()
                .border_color(rgb(BORDER))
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
                    .child(icon_button("bpm-down", "minus", DIM).on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.step_exact_bpm(-1.0, cx)),
                    ))
                    .child(field(&self.bpm_exact_input))
                    .child(icon_button("bpm-up", "plus", DIM).on_click(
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
                        .child(div().text_xs().text_color(rgb(FAINT)).child("–"))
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
                    d.bg(rgb(ACCENT))
                        .border_color(rgb(ACCENT))
                        .text_color(rgb(ON_ACCENT))
                })
                .when(!on, |d| {
                    d.border_color(rgb(BORDER))
                        .text_color(rgb(TEXT))
                        .hover(|s| s.bg(rgb(BUTTON_HOVER)))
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
        for (i, (inst, count)) in self.instruments.iter().take(shown_inst).enumerate() {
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
        let hidden = self.instruments.len().min(60).saturating_sub(FEW);
        if hidden > 0 {
            instruments = instruments.child(
                div()
                    .id("inst-more")
                    .px_2()
                    .py(px(3.0))
                    .text_xs()
                    .text_color(rgb(ACCENT))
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
        for (i, (g, count)) in self.genres.iter().take(30).enumerate() {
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
        let any = self.filter_count() > 0;
        div()
            .id("filter-panel")
            .w(px(272.0))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .border_l_1()
            .border_color(rgb(BORDER))
            .bg(rgb(PANEL))
            .px_4()
            .py_4()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(30.0))
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t(lang, "filters")),
                    )
                    .when(any, |d| {
                        d.child(
                            div()
                                .id("panel-clear")
                                .text_xs()
                                .text_color(rgb(ACCENT))
                                .cursor_pointer()
                                .hover(|s| s.underline())
                                .child(t(lang, "clear"))
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.clear_filters(cx)
                                })),
                        )
                    })
                    .when(self.narrow, |d| {
                        d.child(
                            icon_button("panel-close", "close", DIM).on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.filter_overlay = false;
                                    cx.notify();
                                },
                            )),
                        )
                    }),
            )
            .child(div().child(panel_title(t(lang, "col_type"))).child(types))
            .child(div().child(panel_title("BPM")).child(bpm))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .child(div().flex_1().child(panel_title(t(lang, "key"))))
                            .child(notation),
                    )
                    .child(sharps)
                    .child(naturals)
                    .child(div().pt_1().child(modes))
                    .child(
                        toggle_row("key-compat", t(lang, "compatible"), q.compatible_keys)
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.update_query(cx, |q| q.compatible_keys = !q.compatible_keys)
                            })),
                    ),
            )
            .when(!self.instruments.is_empty(), |d| {
                d.child(
                    div()
                        .child(panel_title(t(lang, "instruments")))
                        .child(instruments),
                )
            })
            .when(!self.genres.is_empty(), |d| {
                d.child(div().child(panel_title(t(lang, "genres"))).child(genres))
            })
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
                .bg(rgba(AI_SOFT))
                .child(icon("sparkle", 14.0, AI))
                .child(div().flex_1().child(text))
                .child(
                    button("close-mode", t(lang, "close"))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.exit_mode(cx))),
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
                .hover(|s| s.text_color(rgb(TEXT)))
                .map(|d| match w {
                    Some(w) => d.flex_none().w(px(w)),
                    None => d.flex_1(),
                })
                .when(on, |d| d.text_color(rgb(TEXT)))
                .child(text)
                .when(on, |d| {
                    d.child(icon(
                        if q.desc { "arrow-down" } else { "arrow-up" },
                        11.0,
                        ACCENT,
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
            .text_color(rgb(FAINT))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(div().flex_none().w(px(40.0)))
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
            .child(div().flex_none().w(px(64.0)))
    }

    fn list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        uniform_list(
            "samples",
            self.rows.len(),
            cx.processor(|this, range: std::ops::Range<usize>, _window, cx| {
                this.load_mini_waves(range.clone());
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
                        rgb(WAVE_PLAYED)
                    } else {
                        rgb(WAVE)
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
        let selected = self.selected == Some(id);
        let playing = self.playing == Some(id) && self.player.is_playing();
        let kind = match row.kind {
            Some(Kind::Loop) => t(lang, "loop"),
            Some(Kind::OneShot) => t(lang, "oneshot"),
            None => "",
        };
        let inst_color = match row.instrument_src {
            Some(Source::Ai) => AI,
            Some(Source::User) => USER,
            _ => DIM,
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
        // Scores show relative to the best match, since raw similarity
        // between a phrase and a sound is small even for a good match.
        let best = self.scores.values().copied().fold(f32::MIN, f32::max);
        let score = self
            .scores
            .get(&id)
            .map(|s| if best > 0.0 { s / best } else { 0.0 });
        let progress = if playing {
            self.player.progress()
        } else {
            None
        };
        let group = SharedString::from(format!("row-{id}"));
        div()
            .id(("row", id as u64))
            .group(group.clone())
            .w_full()
            .h(px(ROW_H))
            .px(px(PAGE_X))
            .flex()
            .items_center()
            .gap_3()
            .text_sm()
            .cursor_pointer()
            .border_b_1()
            .border_color(rgb(ROW_HOVER))
            .when(selected, |d| d.bg(rgb(ROW_SELECTED)))
            .when(!selected, |d| d.hover(|s| s.bg(rgb(ROW_HOVER))))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus, cx);
                    this.row_pressed(ix, ev.position, cx)
                }),
            )
            .child(
                div()
                    .relative()
                    .flex_none()
                    .size(px(40.0))
                    .child(self.cover(row.root_id, &row.pack_dir, 40.0))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .rounded(px(3.0))
                            .bg(rgba(OVERLAY))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(!playing, |d| {
                                d.opacity(0.0)
                                    .group_hover(group.clone(), |s| s.opacity(1.0))
                            })
                            .child(icon(if playing { "pause" } else { "play" }, 14.0, TEXT)),
                    ),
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
                            .when(playing, |d| d.text_color(rgb(WAVE_PLAYED)))
                            .child(row.name.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .text_xs()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .when_some(inst, |d, i| {
                                d.child(div().flex_none().text_color(rgb(inst_color)).child(i))
                                    .child(div().flex_none().text_color(rgb(FAINT)).child("·"))
                            })
                            .child(
                                div()
                                    .text_color(rgb(FAINT))
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(place_text),
                            ),
                    ),
            )
            .when_some(score, |d, s| {
                d.child(
                    div()
                        .flex_none()
                        .w(px(40.0))
                        .text_xs()
                        .text_color(rgb(AI))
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
                    .text_color(rgb(DIM))
                    .child(duration_text(row.duration)),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(40.0))
                    .text_xs()
                    .text_color(rgb(DIM))
                    .child(row.key.map(|(t, m)| key_label(t, m)).unwrap_or_default()),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(40.0))
                    .text_xs()
                    .text_color(rgb(DIM))
                    .child(row.bpm.map(|b| format!("{b:.0}")).unwrap_or_default()),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(64.0))
                    .text_xs()
                    .text_color(rgb(DIM))
                    .child(kind),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(64.0))
                    .flex()
                    .gap_1()
                    .child(
                        icon_button(
                            ("fav", id as u64),
                            if row.favorite { "heart-fill" } else { "heart" },
                            if row.favorite { ACCENT } else { FAINT },
                        )
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| this.toggle_favorite(id, cx),
                        )),
                    )
                    .child(
                        icon_button(("sim", id as u64), "similar", FAINT)
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.find_similar(id, cx)
                            })),
                    ),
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
                .text_color(rgb(DIM))
                .child(t(self.lang, "no_packs"))
                .into_any_element();
        }
        let cols = ((width - 2.0 * (PAGE_X - 8.0)) / PACK_CARD_W)
            .floor()
            .max(1.0) as usize;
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
                            row = row.child(this.pack_card(pi, cx));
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

    fn pack_card(&self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let lang = self.lang;
        let p = &self.packs[i];
        let (root, rel) = (p.root_id, p.rel.clone());
        div()
            .id(("pack", i))
            .w(px(176.0))
            .p_2()
            .rounded(px(4.0))
            .flex()
            .flex_col()
            .gap_1()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(ROW_HOVER)))
            .child(self.cover(p.root_id, &p.rel, 160.0))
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
                    .text_color(rgb(DIM))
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
                        .text_color(rgb(DIM))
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
                        .text_color(rgb(FAINT))
                        .child(t(lang, "drop_hint")),
                )
        } else {
            div().text_color(rgb(DIM)).child(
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
            self.player.progress()
        } else {
            None
        };
        let section = self.selection;
        let cell = self.wave_bounds.clone();
        div()
            .id("wave")
            .flex_1()
            .h(px(60.0))
            .rounded(px(4.0))
            .bg(rgb(FIELD))
            .cursor_crosshair()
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
                                rgba(SECTION),
                            ));
                        }
                        let n = peaks.len().max(1);
                        let bw = w / n as f32;
                        let played = progress.map(|p| (p * n as f32) as usize);
                        for (i, (lo, hi)) in peaks.iter().enumerate() {
                            let top = y0 + h / 2.0 - hi * h / 2.0;
                            let bottom = y0 + h / 2.0 - lo * h / 2.0;
                            let color = if played.is_some_and(|p| i <= p) {
                                rgb(WAVE_PLAYED)
                            } else {
                                rgb(WAVE)
                            };
                            window.paint_quad(fill(
                                rect(x0 + i as f32 * bw, top, bw * 0.85, bottom - top),
                                color,
                            ));
                        }
                        if let Some(p) = progress {
                            window.paint_quad(fill(rect(x0 + p * w, y0, 1.5, h), rgb(PLAYHEAD)));
                        }
                    },
                )
                .size_full(),
            )
    }

    /// The player at the bottom: the chosen sample, its waveform and what can
    /// be done with it.
    fn player_panel(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let row = self.selected_row()?.clone();
        let lang = self.lang;
        let id = row.id;
        let in_collections = self.lib.collections_of(id).unwrap_or_default();
        let analysis = self.lib.analysis(id).ok().flatten();
        let playing = self.player.is_playing() && self.playing == Some(id);
        let prepared_here = self.prepared.as_ref().is_some_and(|p| p.id == id);

        let (root, pack) = (row.root_id, row.pack_dir.clone());
        let name_col = div()
            .w(px(220.0))
            .flex_none()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(row.name.clone()),
            )
            .child(
                div()
                    .id("p-pack")
                    .text_xs()
                    .text_color(rgb(DIM))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .cursor_pointer()
                    .hover(|s| s.text_color(rgb(TEXT)).underline())
                    .child(row.pack.clone())
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.open_pack(root, &pack, cx)
                    })),
            );

        let play = div()
            .id("p-play")
            .flex_none()
            .size(px(40.0))
            .rounded(px(4.0))
            .bg(rgb(ACCENT))
            .hover(|s| s.bg(rgb(ACCENT_HOVER)))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(icon(
                if playing { "pause" } else { "play" },
                16.0,
                ON_ACCENT,
            ))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_play(cx)));

        let path = row.path.clone();
        let mut actions = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .child(
                icon_button(
                    "p-fav",
                    if row.favorite { "heart-fill" } else { "heart" },
                    if row.favorite { ACCENT } else { DIM },
                )
                .on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_favorite(id, cx)),
                ),
            )
            .child(icon_button("p-sim", "similar", DIM).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.find_similar(id, cx)),
            ))
            .child(
                icon_button("p-reveal", "folder", DIM)
                    .on_click(move |_, _, cx| cx.reveal_path(&path)),
            );
        if prepared_here {
            let text = if self.selection.is_some() {
                t(lang, "drag_segment")
            } else {
                t(lang, "drag_adjusted")
            };
            actions = actions.child(
                base_button("p-handle")
                    .bg(rgb(ACCENT))
                    .text_color(rgb(ON_ACCENT))
                    .cursor_grab()
                    .child(icon("drag", 13.0, ON_ACCENT))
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

        let top = div()
            .flex()
            .items_center()
            .gap_4()
            .px_4()
            .pt_3()
            .pb_2()
            .child(self.cover(row.root_id, &row.pack_dir, 56.0))
            .child(name_col)
            .child(play)
            .child(self.waveform(cx))
            .child(actions);

        let labelled = |key: &'static str, text: String, src: String, field_id: &'static str| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_1()
                .child(div().text_color(rgb(FAINT)).child(t(lang, key)))
                .child(div().child(text))
                .when(!src.is_empty(), |d| {
                    d.child(div().text_color(rgb(FAINT)).child(format!("({src})")))
                })
                .child(
                    div()
                        .id(field_id)
                        .text_color(rgb(ACCENT))
                        .cursor_pointer()
                        .hover(|s| s.underline())
                        .child(t(lang, "fix"))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.correcting = if this.correcting == Some(field_id) {
                                None
                            } else {
                                Some(field_id)
                            };
                            cx.notify();
                        })),
                )
        };
        let inst_value = row
            .instrument
            .as_deref()
            .map(|i| label(lang, i))
            .unwrap_or_else(|| t(lang, "unknown").into());
        let genre_value = row
            .genre
            .as_deref()
            .map(|g| label(lang, g))
            .unwrap_or_else(|| t(lang, "unknown").into());
        let mut facts = Vec::new();
        if let Some(b) = row.bpm {
            facts.push(format!("{b:.0} BPM"));
        }
        if let Some((tn, m)) = row.key {
            facts.push(key_label(tn, m));
        }
        if let Some(n) = row.root_note {
            facts.push(format!(
                "{} {}",
                t(lang, "note"),
                soundcrate_core::analysis::note_name(n)
            ));
        }
        facts.push(duration_text(row.duration));
        if let Some(a) = &analysis {
            facts.push(format!("{:.1} LUFS", a.loudness_lufs));
        }

        let mut info = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_4()
            .px_4()
            .pb_3()
            .text_xs()
            .child(labelled(
                "instrument",
                inst_value,
                source_text(lang, row.instrument_src, row.instrument_conf),
                "instrument",
            ))
            .child(labelled(
                "genre",
                genre_value,
                source_text(lang, row.genre_src, None),
                "genre",
            ))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .child(div().text_color(rgb(FAINT)).child(t(lang, "col_type")))
                    .child(
                        chip("d-loop", t(lang, "loop"), row.kind == Some(Kind::Loop)).on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.set_kind(id, Kind::Loop, cx)
                            }),
                        ),
                    )
                    .child(
                        chip("d-os", t(lang, "oneshot"), row.kind == Some(Kind::OneShot)).on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.set_kind(id, Kind::OneShot, cx)
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(rgb(DIM))
                    .child(facts.join(" · ")),
            );
        if !self.collections.is_empty() {
            let mut colls = div().flex().flex_none().items_center().gap_1().child(
                div()
                    .text_color(rgb(FAINT))
                    .child(t(lang, "in_collections")),
            );
            for c in &self.collections {
                let cid = c.id;
                colls = colls.child(
                    chip(
                        ("d-coll", cid as u64),
                        c.name.clone(),
                        in_collections.contains(&cid),
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| this.toggle_in_collection(cid, id, cx),
                    )),
                );
            }
            info = info.child(colls);
        }
        if !prepared_here {
            info = info.child(div().text_color(rgb(FAINT)).child(t(lang, "select_hint")));
        }

        let mut panel = div()
            .flex()
            .flex_none()
            .flex_col()
            .border_t_1()
            .border_color(rgb(BORDER))
            .bg(rgb(PANEL))
            .child(top)
            .child(info);
        if let Some(field_id) = self.correcting {
            panel = panel.child(self.correction_chips(id, field_id, cx));
        }
        Some(panel)
    }

    fn correction_chips(
        &self,
        id: i64,
        field_id: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.lang;
        let table = if field_id == "instrument" {
            soundcrate_core::tags::INSTRUMENTS
        } else {
            soundcrate_core::tags::GENRES
        };
        let mut chips =
            div().flex().flex_wrap().gap_1().px_3().pb_3().child(
                chip("fix-auto", t(lang, "reset"), false).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| this.correct(id, field_id, None, cx),
                )),
            );
        for (i, (value, _)) in table.iter().enumerate() {
            chips = chips.child(
                chip(("fix", i), label(lang, value), false).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| this.correct(id, field_id, Some(value), cx),
                )),
            );
        }
        chips
    }

    fn status_bar(&self) -> impl IntoElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .px_3()
            .h(px(24.0))
            .bg(rgb(PANEL))
            .border_t_1()
            .border_color(rgb(BORDER))
            .text_xs()
            .text_color(rgb(DIM))
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(self.status.clone()),
            )
    }

    /// The settings page: its parts on the left, the chosen part on the right.
    fn settings_page(&self, section: Section, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let mut nav = div()
            .w(px(200.0))
            .flex_none()
            .h_full()
            .pt_4()
            .border_r_1()
            .border_color(rgb(BORDER))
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
                        d.bg(rgba(ACCENT_SOFT)).font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(s != section, |d| {
                        d.text_color(rgb(DIM))
                            .hover(|h| h.bg(rgb(ROW_HOVER)).text_color(rgb(TEXT)))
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
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .h(px(56.0))
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(
                        icon_button("settings-back", "back", TEXT).on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.settings = None;
                                cx.notify();
                            },
                        )),
                    )
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(
                        if section == Section::About {
                            t(lang, "about")
                        } else {
                            t(lang, "settings")
                        },
                    )),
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
        let mut langs = segments().w(px(320.0));
        for l in Lang::ALL {
            langs = langs.child(
                segment(("lang", l as usize), l.native_name(), l == lang)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_lang(l, cx))),
            );
        }
        let flat = flats();
        let notation = segments()
            .w(px(320.0))
            .child(
                segment("set-sharp", t(lang, "sharps"), !flat)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.set_flats(false, cx))),
            )
            .child(
                segment("set-flat", t(lang, "flats"), flat)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.set_flats(true, cx))),
            );
        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(setting_block(
                t(lang, "language"),
                t(lang, "language_hint"),
                langs,
            ))
            .child(setting_block(
                t(lang, "key_names"),
                t(lang, "key_names_hint"),
                notation,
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
            .border_color(rgb(BORDER))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .h(px(30.0))
                    .text_xs()
                    .text_color(rgb(FAINT))
                    .bg(rgb(PANEL))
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
                    .border_color(rgb(BORDER))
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
                                        .text_color(rgb(FAINT))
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
                                    .bg(rgb(if r.online { AI } else { FAINT })),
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
                                .text_color(rgb(DIM))
                                .cursor_pointer()
                                .hover(|s| s.text_color(rgb(TEXT)).underline())
                                .child(t(lang, "remove"))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.remove_root(rid, cx)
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
                    .border_color(rgb(BORDER))
                    .child(icon("collection", 14.0, DIM))
                    .child(div().flex_1().child(c.name.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(FAINT))
                            .child(count(lang, c.files, "sample", "samples")),
                    )
                    .child(icon_button(("rm-coll", cid as u64), "close", DIM).on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.delete_collection(cid, cx)
                        }),
                    )),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(setting_block(
                t(lang, "folders"),
                t(lang, "library_hint"),
                div().flex().flex_col().gap_3().child(table).child(actions),
            ))
            .when(!self.collections.is_empty(), |d| {
                d.child(setting_block(t(lang, "collections"), "", colls))
            })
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
                    .text_color(rgb(DIM))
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
                    .bg(rgb(FIELD))
                    .border_1()
                    .border_color(rgb(BORDER))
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
        let (model_text, color) = match &self.model {
            ModelState::Missing => (t(lang, "models_missing").to_string(), DIM),
            ModelState::Downloading(done, total) => (download_text(lang, *done, *total), DIM),
            ModelState::DownloadFailed(e) => {
                (format!("{}: {e}", t(lang, "models_download_failed")), USER)
            }
            ModelState::Loading => (t(lang, "models_loading").to_string(), DIM),
            ModelState::Ready => (t(lang, "models_ready").to_string(), AI),
            ModelState::Failed(e) => (format!("{}: {e}", t(lang, "models_failed")), USER),
        };
        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(DIM))
                    .child(t(lang, "model_hint")),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_color(rgb(color)).child(model_text))
                    .when(self.model == ModelState::Ready, |d| {
                        d.child(div().text_xs().text_color(rgb(DIM)).child(format!(
                            "{}: {} / {}",
                            t(lang, "heard_by_ai"),
                            num(lang, s.embedded),
                            num(lang, s.files)
                        )))
                    })
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(FAINT))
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
                    .when(matches!(self.model, ModelState::DownloadFailed(_)), |d| {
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
        let rows: [(&str, &str); 6] = [
            ("↑ ↓", t(lang, "sc_move")),
            (t(lang, "space"), t(lang, "sc_play")),
            ("F", t(lang, "sc_fav")),
            ("S", t(lang, "sc_similar")),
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
                    .border_color(rgb(BORDER))
                    .child(div().flex_1().child(what))
                    .child(
                        div()
                            .px_2()
                            .py(px(2.0))
                            .rounded(px(3.0))
                            .bg(rgb(FIELD))
                            .border_1()
                            .border_color(rgb(BORDER))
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
        let credit = |name: &'static str, by: &'static str, license: &'static str| {
            div()
                .flex()
                .items_center()
                .h(px(34.0))
                .border_b_1()
                .border_color(rgb(BORDER))
                .child(div().flex_1().child(name))
                .child(div().w(px(140.0)).text_xs().text_color(rgb(DIM)).child(by))
                .child(
                    div()
                        .w(px(90.0))
                        .text_xs()
                        .text_color(rgb(FAINT))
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
                            .child(div().text_sm().text_color(rgb(DIM)).child(format!(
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
            .child(setting_block(
                t(lang, "credits"),
                "",
                div()
                    .flex()
                    .flex_col()
                    .child(credit("CLAP", "LAION", "Apache-2.0"))
                    .child(credit("GPUI", "Zed Industries", "Apache-2.0"))
                    .child(credit("ONNX Runtime", "Microsoft", "MIT"))
                    .child(credit("IBM Plex Sans", "IBM", "OFL-1.1"))
                    .child(credit("Unbounded", "NaN.xyz", "OFL-1.1")),
            ))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(FAINT))
                    .child(format!("© 2026 Hugo Masuk · {}", t(lang, "license"))),
            )
    }
}

impl Render for Browser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.narrow = window.viewport_size().width < px(NARROW_W);
        let packs_page = self.place == Place::Packs && matches!(self.mode, Mode::Normal);
        let no_library = self.roots.is_empty();
        let body = if no_library {
            self.empty(cx).into_any_element()
        } else if packs_page {
            let width = f32::from(window.viewport_size().width)
                - 224.0
                - if self.filter_panel && !self.narrow {
                    272.0
                } else {
                    0.0
                };
            self.packs_grid(width, cx).into_any_element()
        } else if self.rows.is_empty() {
            self.empty(cx).into_any_element()
        } else {
            self.list(cx).into_any_element()
        };
        let show_list = !no_library && !packs_page && !self.rows.is_empty();
        let page = div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .when(!no_library, |d| {
                d.child(self.page_header(packs_page, cx))
                    .children(self.mode_banner(cx))
                    .when(!packs_page, |d| d.children(self.active_filters(cx)))
            })
            .when(show_list, |d| d.child(self.list_header(cx)))
            .child(body);
        let center = div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(self.top_bar(cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .flex()
                    .overflow_hidden()
                    .child(page)
                    .when(self.filters_shown() && !packs_page && !no_library, |d| {
                        let panel = self.filter_panel(cx);
                        if self.narrow {
                            d.child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .right_0()
                                    .bottom_0()
                                    .occlude()
                                    .child(panel),
                            )
                        } else {
                            d.child(panel)
                        }
                    }),
            );
        div()
            .id("browser")
            .key_context("Browser")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .font_family(UI_FONT)
            .text_color(rgb(TEXT))
            .text_sm()
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::play_pause))
            .on_action(cx.listener(Self::favorite_action))
            .on_action(cx.listener(Self::similar_action))
            .on_action(cx.listener(Self::focus_search))
            .on_action(cx.listener(Self::escape))
            .on_mouse_move(cx.listener(Self::mouse_moved))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.press = None;
                    this.wave_up(cx);
                }),
            )
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| this.dropped(paths, cx)))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .overflow_hidden()
                    .child(self.sidebar(cx))
                    .map(|d| match self.settings {
                        Some(section) => d.child(self.settings_page(section, cx)),
                        None => d.child(center),
                    }),
            )
            .children(self.player_panel(cx))
            .child(self.status_bar())
    }
}

fn download_text(lang: Lang, done: u64, total: u64) -> String {
    const MB: u64 = 1_000_000;
    if total == 0 {
        return format!("{}…", t(lang, "models_downloading"));
    }
    format!(
        "{} {}% ({} / {} MB)",
        t(lang, "models_downloading"),
        done * 100 / total,
        done / MB,
        total / MB
    )
}
