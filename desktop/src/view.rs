//! How the browser looks: the side bar, the pages (sounds, packs, one pack),
//! the filter panel, the player at the bottom, the status line and settings.

use std::sync::{Arc, LazyLock};

use gpui::{
    AnyElement, Bounds, ClickEvent, Context, Div, ElementId, ExternalPaths, FontWeight, Image,
    ImageFormat, MouseButton, MouseDownEvent, Render, SharedString, Stateful, Svg, Window, canvas,
    div, fill, img, point, prelude::*, px, rgb, rgba, size, svg, uniform_list,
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
use crate::theme::*;
use crate::{Browser, Mode, Place, key_label, note_label};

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

/// BPM ranges the filter panel offers.
const BPMS: [(Option<f32>, Option<f32>, &str); 6] = [
    (None, None, ""),
    (Some(60.0), Some(90.0), "60–90"),
    (Some(90.0), Some(110.0), "90–110"),
    (Some(110.0), Some(130.0), "110–130"),
    (Some(130.0), Some(150.0), "130–150"),
    (Some(150.0), None, "150+"),
];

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

fn segments() -> Div {
    div()
        .flex()
        .gap(px(2.0))
        .p(px(2.0))
        .rounded(px(4.0))
        .bg(rgb(FIELD))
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
                        this.settings_open = !this.settings_open;
                        cx.notify();
                    },
                )),
            )
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let place = &self.place;
        let in_packs = matches!(place, Place::Packs | Place::Pack { .. });
        let mut list = div()
            .id("sidebar")
            .w(px(224.0))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .bg(rgb(PANEL))
            .border_r_1()
            .border_color(rgb(BORDER))
            .text_sm()
            .pb_4()
            .child(
                div()
                    .h(px(56.0))
                    .px_4()
                    .flex()
                    .items_center()
                    .gap_2()
                    .font_weight(FontWeight::BOLD)
                    .text_base()
                    .child(img(LOGO.clone()).size(px(24.0)).flex_none())
                    .child("Soundcrate"),
            )
            .child(heading(t(lang, "explore")))
            .child(
                side_item(
                    "all",
                    "sounds",
                    t(lang, "sounds"),
                    Some(self.stats.files),
                    *place == Place::All,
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
            .child(heading(t(lang, "your_library")))
            .child(
                side_item(
                    "favs",
                    "heart",
                    t(lang, "favorites"),
                    None,
                    *place == Place::Favorites,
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
                    *place == Place::Recent,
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
                    *place == Place::Duplicates,
                )
                .on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.set_place(Place::Duplicates, cx)
                    }),
                ),
            )
            .child(heading(t(lang, "collections")));
        for c in &self.collections {
            let id = c.id;
            list = list.child(
                side_item(
                    ("coll", id as u64),
                    "collection",
                    c.name.clone(),
                    Some(c.files),
                    *place == Place::Collection(id),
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
        } else {
            list = list.child(
                side_item("new-coll", "plus", t(lang, "new_collection"), None, false)
                    .text_color(rgb(DIM))
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.start_new_collection(window, cx)
                    })),
            );
        }
        list = list.child(heading(t(lang, "folders")));
        for r in &self.roots {
            let id = r.id;
            let name = if r.online {
                r.name.clone()
            } else {
                format!("{} ({})", r.name, t(lang, "offline"))
            };
            list = list.child(
                side_item(
                    ("root", id as u64),
                    "folder",
                    name,
                    Some(r.files),
                    *place == Place::Root(id),
                )
                .when(!r.online, |d| d.text_color(rgb(FAINT)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.set_place(Place::Root(id), cx)
                })),
            );
        }
        list.child(
            div().px_4().pt_2().child(
                primary("add-folder", format!("+ {}", t(lang, "add_folder")))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.add_folder(cx))),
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

    /// The sort order and the button that shows or hides the filters.
    fn list_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let sort_label = match self.query.sort {
            Sort::Folder => t(lang, "sort_folder"),
            Sort::Name => t(lang, "sort_name"),
            Sort::Bpm => t(lang, "sort_bpm"),
            Sort::Key => t(lang, "sort_key"),
            Sort::Duration => t(lang, "sort_duration"),
            Sort::Recent => t(lang, "sort_recent"),
        };
        let n = self.filter_count();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .child(
                icon_text_button(
                    "sort",
                    "sort",
                    format!("{}: {sort_label}", t(lang, "sort")),
                    false,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    let next = match this.query.sort {
                        Sort::Folder => Sort::Name,
                        Sort::Name => Sort::Bpm,
                        Sort::Bpm => Sort::Key,
                        Sort::Key => Sort::Duration,
                        Sort::Duration => Sort::Recent,
                        Sort::Recent => Sort::Folder,
                    };
                    this.update_query(cx, |q| q.sort = next);
                })),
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

    fn page_header(&self, packs_page: bool, cx: &mut Context<Self>) -> AnyElement {
        let lang = self.lang;
        if let Place::Pack { root, dir } = &self.place {
            return self.pack_header(*root, dir, cx).into_any_element();
        }
        let subtitle = if packs_page {
            count(lang, self.packs.len() as i64, "pack", "packs")
        } else {
            count(lang, self.rows.len() as i64, "sample", "samples")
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
        let mut facts = vec![count(
            lang,
            pack.map_or(self.rows.len() as i64, |p| p.files),
            "sample",
            "samples",
        )];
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
            tags.push(("f-bpm", bpm_text(q.bpm_min, q.bpm_max), |q| {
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
            row = row.child(filter_tag(id, text).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.update_query(cx, clear)),
            ));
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

        let types = segments()
            .child(segment("k-all", t(lang, "all"), kind.is_none()).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| this.update_query(cx, |q| q.kind = None)),
            ))
            .child(
                segment("k-loop", t(lang, "loops"), kind == Some(Kind::Loop)).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.update_query(cx, |q| q.kind = Some(Kind::Loop))
                    }),
                ),
            )
            .child(
                segment("k-os", t(lang, "one_shots"), kind == Some(Kind::OneShot)).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.update_query(cx, |q| q.kind = Some(Kind::OneShot))
                    }),
                ),
            );

        let mut bpm = div().flex().flex_wrap().gap_1();
        for (i, (lo, hi, text)) in BPMS.iter().enumerate() {
            let on = q.bpm_min == *lo && q.bpm_max == *hi;
            let (lo, hi) = (*lo, *hi);
            let text = if text.is_empty() {
                t(lang, "bpm_any")
            } else {
                text
            };
            bpm = bpm.child(chip(("bpm", i), text, on).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.update_query(cx, |q| {
                        q.bpm_min = lo;
                        q.bpm_max = hi;
                    })
                },
            )));
        }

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

        let mut instruments = div().flex().flex_wrap().gap_1();
        for (i, (inst, count)) in self.instruments.iter().take(30).enumerate() {
            let on = q.instrument.as_deref() == Some(inst.as_str());
            let value = inst.clone();
            instruments = instruments.child(
                chip(("inst", i), format!("{} {count}", label(lang, inst)), on).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let v = value.clone();
                        this.update_query(cx, |q| {
                            q.instrument = (q.instrument.as_deref() != Some(&v)).then_some(v)
                        })
                    }),
                ),
            );
        }
        let mut genres = div().flex().flex_wrap().gap_1();
        for (i, (g, count)) in self.genres.iter().take(30).enumerate() {
            let on = q.genre.as_deref() == Some(g.as_str());
            let value = g.clone();
            genres = genres.child(
                chip(("genre", i), format!("{} {count}", label(lang, g)), on).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let v = value.clone();
                        this.update_query(cx, |q| {
                            q.genre = (q.genre.as_deref() != Some(&v)).then_some(v)
                        })
                    }),
                ),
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
                    .child(panel_title(t(lang, "key")))
                    .child(sharps)
                    .child(naturals)
                    .child(div().pt_1().child(modes))
                    .child(div().pt_1().flex().child(
                        chip("key-compat", t(lang, "compatible"), q.compatible_keys).on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.update_query(cx, |q| q.compatible_keys = !q.compatible_keys)
                            }),
                        ),
                    )),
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

    fn list_header(&self) -> impl IntoElement {
        let lang = self.lang;
        let ranked = !self.scores.is_empty();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .px(px(PAGE_X))
            .h(px(28.0))
            .text_xs()
            .text_color(rgb(FAINT))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(div().flex_none().w(px(40.0)))
            .child(div().flex_1().child(t(lang, "col_name")))
            .when(ranked, |d| {
                d.child(div().flex_none().w(px(40.0)).child("%"))
            })
            .when(!self.narrow, |d| {
                d.child(div().flex_none().w(px(MINI_WAVE_W)))
            })
            .child(
                div()
                    .flex_none()
                    .w(px(52.0))
                    .whitespace_nowrap()
                    .child(t(lang, "col_len")),
            )
            .child(div().flex_none().w(px(40.0)).child(t(lang, "key")))
            .child(div().flex_none().w(px(40.0)).child("BPM"))
            .child(div().flex_none().w(px(64.0)).child(t(lang, "col_type")))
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
            div()
                .text_color(rgb(DIM))
                .child(if self.loaded && self.scanning.is_none() {
                    t(lang, "no_results")
                } else {
                    "…"
                })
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

    fn status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let s = self.stats;
        let paused = self.paused();
        let mut progress = Vec::new();
        if let Some((_, p)) = self.scanning {
            progress.push(format!(
                "{} · {} {}…",
                t(lang, "looking"),
                num(lang, p.found as i64),
                t(lang, "found")
            ));
        }
        if let ModelState::Downloading(done, total) = self.model {
            progress.push(download_text(lang, done, total));
        }
        if s.files > 0 {
            if s.analyzed < s.files {
                progress.push(format!(
                    "{} {} / {}",
                    t(lang, "analyzing"),
                    num(lang, s.analyzed),
                    num(lang, s.files)
                ));
            }
            if self.model == ModelState::Ready && s.embedded < s.files {
                progress.push(format!(
                    "{} {} / {}",
                    t(lang, "listening"),
                    num(lang, s.embedded),
                    num(lang, s.files)
                ));
            }
            if progress.is_empty() {
                progress.push(t(lang, "all_done").into());
            }
        }
        let working = s.files > 0
            && (s.analyzed < s.files || (self.model == ModelState::Ready && s.embedded < s.files));
        div()
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_1()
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
            .child(div().child(if paused {
                format!("{} ({})", progress.join(" · "), t(lang, "paused"))
            } else {
                progress.join(" · ")
            }))
            .when(working || paused, |d| {
                d.child(
                    button(
                        "pause",
                        if paused {
                            t(lang, "resume")
                        } else {
                            t(lang, "pause")
                        },
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_pause(cx))),
                )
            })
    }

    fn settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let section = |title: &'static str| {
            div()
                .pt_3()
                .pb_1()
                .text_xs()
                .text_color(rgb(FAINT))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_uppercase())
        };
        let mut langs = div().flex().gap_1();
        for l in Lang::ALL {
            langs = langs.child(
                chip(("lang", l as usize), l.native_name(), l == lang)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_lang(l, cx))),
            );
        }
        let mut keys = div().flex().flex_wrap().gap_1().child(
            chip("pk-none", t(lang, "none"), self.project_key.is_none()).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| this.set_project_key(None, cx)),
            ),
        );
        let minor = self.project_key.is_none_or(|k| k.1);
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
        keys = keys.child(
            chip(
                "pk-mode",
                if minor {
                    t(lang, "minor")
                } else {
                    t(lang, "major")
                },
                false,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                if let Some((n, m)) = this.project_key {
                    this.set_project_key(Some((n, !m)), cx)
                }
            })),
        );
        let model_text = match &self.model {
            ModelState::Missing => t(lang, "models_missing").to_string(),
            ModelState::Downloading(done, total) => download_text(lang, *done, *total),
            ModelState::DownloadFailed(e) => format!("{}: {e}", t(lang, "models_download_failed")),
            ModelState::Loading => t(lang, "models_loading").to_string(),
            ModelState::Ready => t(lang, "models_ready").to_string(),
            ModelState::Failed(e) => format!("{}: {e}", t(lang, "models_failed")),
        };
        let panel =
            div()
                .id("settings-panel")
                .w(px(560.0))
                .max_h(px(620.0))
                .overflow_y_scroll()
                .p_4()
                .rounded_lg()
                .bg(rgb(PANEL))
                .border_1()
                .border_color(rgb(BORDER))
                .flex()
                .flex_col()
                .gap_1()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(t(lang, "settings")),
                        )
                        .child(
                            button("settings-close", t(lang, "close")).on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.settings_open = false;
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .child(section(t(lang, "language")))
                .child(langs)
                .child(section(t(lang, "project")))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .child(
                            div()
                                .w(px(110.0))
                                .text_color(rgb(DIM))
                                .child(t(lang, "project_bpm")),
                        )
                        .child(
                            div()
                                .w(px(80.0))
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(rgb(FIELD))
                                .border_1()
                                .border_color(rgb(BORDER))
                                .child(self.bpm_input.clone()),
                        ),
                )
                .child(
                    div()
                        .pt_1()
                        .text_xs()
                        .text_color(rgb(DIM))
                        .child(t(lang, "project_key")),
                )
                .child(keys)
                .child(div().flex().pt_2().child(
                    chip("match-2", t(lang, "match_project"), self.match_project).on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_match_project(cx)),
                    ),
                ))
                .child(section(t(lang, "models")))
                .child(div().text_xs().child(model_text))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(FAINT))
                        .child(self.models_dir().display().to_string()),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .pt_1()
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
                .child(section(t(lang, "folders")))
                .children(self.roots.iter().map(|r| {
                    let rid = r.id;
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .child(
                            div()
                                .flex_1()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(r.path.display().to_string()),
                        )
                        .child(
                            button(("rm-root", rid as u64), t(lang, "remove_folder")).on_click(
                                cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.remove_root(rid, cx)
                                }),
                            ),
                        )
                }))
                .child(div().flex().pt_1().child(
                    button("purge", t(lang, "clean_missing")).on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.purge_missing(cx)),
                    ),
                ))
                .children(self.collections.iter().map(|c| {
                    let cid = c.id;
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .child(div().flex_1().child(format!(
                            "{}: {}",
                            t(lang, "collections"),
                            c.name
                        )))
                        .child(button(("rm-coll", cid as u64), "×").on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| this.delete_collection(cid, cx),
                        )))
                }))
                .child(section(t(lang, "version")))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(DIM))
                        .child(format!("Soundcrate {}", env!("CARGO_PKG_VERSION"))),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(FAINT))
                        .child(t(lang, "shortcuts")),
                );
        div()
            .id("settings-overlay")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .bg(rgba(OVERLAY))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.settings_open = false;
                    cx.notify();
                }),
            )
            .child(panel)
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
            .when(show_list, |d| d.child(self.list_header()))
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
                    .child(center),
            )
            .children(self.player_panel(cx))
            .child(self.status_bar(cx))
            .when(self.settings_open, |d| d.child(self.settings(cx)))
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
