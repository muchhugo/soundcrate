//! How the browser looks: sidebar, search and filters, the list, the detail
//! panel with the waveform, the status line and the settings.

use std::sync::{Arc, LazyLock};

use gpui::{
    AnyElement, Bounds, ClickEvent, Context, Div, ElementId, ExternalPaths, FontWeight, Image,
    ImageFormat, MouseButton, MouseDownEvent, Render, SharedString, Stateful, Window, canvas, div,
    fill, img, point, prelude::*, px, rgb, rgba, size, uniform_list,
};

/// The app icon, small, for the top bar.
static LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../../assets/icons/soundcrate-64.png").to_vec(),
    ))
});

use soundcrate_core::db::{Row, Sort, Source};
use soundcrate_core::tags::Kind;

use crate::engine::ModelState;
use crate::i18n::{Lang, label, t};
use crate::{Browser, Mode, Place, key_label, note_label};

const BG: u32 = 0x151518;
const PANEL: u32 = 0x1d1d21;
const BORDER: u32 = 0x2a2a31;
const ROW_HOVER: u32 = 0x24242a;
const ROW_SELECTED: u32 = 0x2e2648;
const TEXT: u32 = 0xe8e8ec;
const DIM: u32 = 0x8b8b94;
const FAINT: u32 = 0x5c5c66;
const ACCENT: u32 = 0x7c3aed;
const ACCENT_SOFT: u32 = 0x7c3aed40;
const AI: u32 = 0x38bdf8;
const USER: u32 = 0x4ade80;
const STAR: u32 = 0xfbbf24;

fn chip(id: impl Into<ElementId>, text: impl Into<SharedString>, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .px_2()
        .py(px(3.0))
        .rounded_md()
        .text_xs()
        .cursor_pointer()
        .when(on, |d| d.bg(rgb(ACCENT)).text_color(rgb(0xffffff)))
        .when(!on, |d| {
            d.bg(rgb(0x26262c))
                .text_color(rgb(TEXT))
                .hover(|s| s.bg(rgb(0x303038)))
        })
        .child(text.into())
}

fn base_button(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .px_3()
        .py_1()
        .rounded_md()
        .text_xs()
        .cursor_pointer()
        .child(text.into())
}

fn button(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    base_button(id, text)
        .bg(rgb(0x2a2a31))
        .text_color(rgb(TEXT))
        .hover(|s| s.bg(rgb(0x34343c)))
}

fn primary(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    base_button(id, text)
        .bg(rgb(ACCENT))
        .text_color(rgb(0xffffff))
        .hover(|s| s.bg(rgb(0x8b5cf6)))
}

fn heading(text: &'static str) -> Div {
    div()
        .px_3()
        .pt_4()
        .pb_1()
        .text_xs()
        .text_color(rgb(FAINT))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.to_uppercase())
}

fn side_item(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    count: Option<i64>,
    on: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .mx_2()
        .px_2()
        .py_1()
        .rounded_md()
        .flex()
        .items_center()
        .gap_2()
        .cursor_pointer()
        .when(on, |d| d.bg(rgba(ACCENT_SOFT)))
        .when(!on, |d| d.hover(|s| s.bg(rgb(ROW_HOVER))))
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

impl Browser {
    fn top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let sort_label = match self.query.sort {
            Sort::Folder => t(lang, "sort_folder"),
            Sort::Name => t(lang, "sort_name"),
            Sort::Bpm => t(lang, "sort_bpm"),
            Sort::Key => t(lang, "sort_key"),
            Sort::Duration => t(lang, "sort_duration"),
            Sort::Recent => t(lang, "sort_recent"),
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .bg(rgb(PANEL))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .w(px(218.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_2()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(TEXT))
                    .child(img(LOGO.clone()).size(px(22.0)).flex_none())
                    .child("Soundcrate"),
            )
            .child(
                div()
                    .flex_1()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(rgb(0x101013))
                    .border_1()
                    .border_color(if self.phrase_mode {
                        rgb(AI)
                    } else {
                        rgb(BORDER)
                    })
                    .child(self.search.clone()),
            )
            .child(
                chip(
                    "phrase",
                    format!("✦ {}", t(lang, "by_sound")),
                    self.phrase_mode,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.toggle_phrase_mode(window, cx)
                })),
            )
            .child(
                chip(
                    "match",
                    format!("♪ {}", t(lang, "match_short")),
                    self.match_project,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_match_project(cx))),
            )
            .child(
                button("sort", format!("{}: {sort_label}", t(lang, "sort"))).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        let next = match this.query.sort {
                            Sort::Folder => Sort::Name,
                            Sort::Name => Sort::Bpm,
                            Sort::Bpm => Sort::Key,
                            Sort::Key => Sort::Duration,
                            Sort::Duration => Sort::Recent,
                            Sort::Recent => Sort::Folder,
                        };
                        this.update_query(cx, |q| q.sort = next);
                    },
                )),
            )
            .child(
                button("settings", format!("⚙ {}", t(lang, "settings"))).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        this.settings_open = !this.settings_open;
                        cx.notify();
                    },
                )),
            )
    }

    fn sidebar(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let place = self.place;
        let mut list = div()
            .id("sidebar")
            .w(px(230.0))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .bg(rgb(PANEL))
            .border_r_1()
            .border_color(rgb(BORDER))
            .text_sm()
            .pb_4()
            .child(heading(t(lang, "library")))
            .child(
                side_item(
                    "all",
                    t(lang, "all_samples"),
                    Some(self.stats.files),
                    place == Place::All,
                )
                .on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| this.set_place(Place::All, cx)),
                ),
            )
            .child(
                side_item(
                    "favs",
                    format!("★ {}", t(lang, "favorites")),
                    None,
                    place == Place::Favorites,
                )
                .on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| this.set_place(Place::Favorites, cx)),
                ),
            )
            .child(
                side_item("recent", t(lang, "recent"), None, place == Place::Recent).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| this.set_place(Place::Recent, cx)),
                ),
            )
            .child(
                side_item(
                    "dups",
                    t(lang, "duplicates"),
                    None,
                    place == Place::Duplicates,
                )
                .on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.set_place(Place::Duplicates, cx)
                    }),
                ),
            )
            .child(heading(t(lang, "folders")));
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
                    name,
                    Some(r.files),
                    place == Place::Root(id),
                )
                .when(!r.online, |d| d.text_color(rgb(FAINT)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.set_place(Place::Root(id), cx)
                })),
            );
        }
        list = list.child(
            div().px_3().pt_2().child(
                primary("add-folder", format!("+ {}", t(lang, "add_folder")))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.add_folder(cx))),
            ),
        );
        list = list.child(heading(t(lang, "collections")));
        for c in &self.collections {
            let id = c.id;
            list = list.child(
                side_item(
                    ("coll", id as u64),
                    c.name.clone(),
                    Some(c.files),
                    place == Place::Collection(id),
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
                    .rounded_md()
                    .bg(rgb(0x101013))
                    .border_1()
                    .border_color(rgb(ACCENT))
                    .child(input.clone()),
            );
        } else {
            list = list.child(div().px_3().pt_1().child(
                button("new-coll", format!("+ {}", t(lang, "new_collection"))).on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.start_new_collection(window, cx)
                    }),
                ),
            ));
        }
        let _ = window;
        list
    }

    fn filters(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let q = &self.query;
        let kind = q.kind;
        let mut row1 = div()
            .id("filters-1")
            .flex()
            .items_center()
            .gap_1()
            .px_3()
            .py_2()
            .overflow_x_scroll()
            .child(chip("k-all", t(lang, "all"), kind.is_none()).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| this.update_query(cx, |q| q.kind = None)),
            ))
            .child(
                chip("k-loop", t(lang, "loops"), kind == Some(Kind::Loop)).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        this.update_query(cx, |q| {
                            q.kind = (q.kind != Some(Kind::Loop)).then_some(Kind::Loop)
                        })
                    },
                )),
            )
            .child(
                chip("k-os", t(lang, "one_shots"), kind == Some(Kind::OneShot)).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.update_query(cx, |q| {
                            q.kind = (q.kind != Some(Kind::OneShot)).then_some(Kind::OneShot)
                        })
                    }),
                ),
            )
            .child(div().w(px(1.0)).h(px(16.0)).mx_1().bg(rgb(BORDER)));
        for (i, (inst, count)) in self.instruments.iter().take(18).enumerate() {
            let on = q.instrument.as_deref() == Some(inst.as_str());
            let value = inst.clone();
            row1 = row1.child(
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
        let any_filter = q.kind.is_some()
            || q.instrument.is_some()
            || q.genre.is_some()
            || q.key.is_some()
            || q.bpm_min.is_some()
            || q.bpm_max.is_some();
        let bar = div()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(div().flex_1().overflow_hidden().child(row1))
            .child(
                div()
                    .flex()
                    .gap_1()
                    .px_2()
                    .child(
                        chip("more", t(lang, "more_filters"), self.more_filters).on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.more_filters = !this.more_filters;
                                cx.notify();
                            }),
                        ),
                    )
                    .when(any_filter, |d| {
                        d.child(button("clear", t(lang, "clear_filters")).on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| this.clear_filters(cx)),
                        ))
                    }),
            );
        let mut out = div().flex().flex_col().child(bar);
        if self.more_filters {
            out = out.child(self.more_filter_rows(cx));
        }
        out
    }

    fn more_filter_rows(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let q = &self.query;
        let mut genres = div()
            .id("genres")
            .flex()
            .items_center()
            .gap_1()
            .px_3()
            .py_1()
            .overflow_x_scroll()
            .child(
                div()
                    .w(px(70.0))
                    .flex_none()
                    .text_xs()
                    .text_color(rgb(DIM))
                    .child(t(lang, "genre")),
            );
        for (i, (g, count)) in self.genres.iter().take(24).enumerate() {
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
        const BPMS: [(Option<f32>, Option<f32>, &str); 6] = [
            (None, None, ""),
            (Some(60.0), Some(90.0), "60–90"),
            (Some(90.0), Some(110.0), "90–110"),
            (Some(110.0), Some(130.0), "110–130"),
            (Some(130.0), Some(150.0), "130–150"),
            (Some(150.0), None, "150+"),
        ];
        let mut bpm = div().flex().items_center().gap_1().px_3().py_1().child(
            div()
                .w(px(70.0))
                .flex_none()
                .text_xs()
                .text_color(rgb(DIM))
                .child("BPM"),
        );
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
        let mut key = div()
            .id("keys")
            .flex()
            .items_center()
            .gap_1()
            .px_3()
            .py_1()
            .overflow_x_scroll()
            .child(
                div()
                    .w(px(70.0))
                    .flex_none()
                    .text_xs()
                    .text_color(rgb(DIM))
                    .child(t(lang, "key")),
            )
            .child(chip("key-any", t(lang, "any"), q.key.is_none()).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| this.update_query(cx, |q| q.key = None)),
            ));
        let minor = q.key.is_none_or(|k| k.1);
        for n in 0..12u8 {
            let on = q.key.is_some_and(|k| k.0 == n);
            key = key.child(
                chip(("key", n as usize), note_label(n), on).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        this.update_query(cx, |q| {
                            let minor = q.key.is_none_or(|k| k.1);
                            q.key = (q.key.map(|k| k.0) != Some(n)).then_some((n, minor));
                        })
                    },
                )),
            );
        }
        key = key
            .child(
                chip(
                    "key-mode",
                    if minor {
                        t(lang, "minor")
                    } else {
                        t(lang, "major")
                    },
                    false,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.update_query(cx, |q| {
                        if let Some(k) = q.key.as_mut() {
                            k.1 = !k.1;
                        }
                    })
                })),
            )
            .child(
                chip("key-compat", t(lang, "compatible"), q.compatible_keys).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        this.update_query(cx, |q| q.compatible_keys = !q.compatible_keys)
                    },
                )),
            );
        div()
            .flex()
            .flex_col()
            .pb_1()
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(genres)
            .child(bpm)
            .child(key)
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
                .items_center()
                .gap_2()
                .px_3()
                .py_1()
                .bg(rgba(0x38bdf822))
                .border_b_1()
                .border_color(rgb(BORDER))
                .child(div().text_color(rgb(AI)).child("✦"))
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
            .items_center()
            .gap_2()
            .px_3()
            .h(px(26.0))
            .text_xs()
            .text_color(rgb(FAINT))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(div().flex_none().w(px(18.0)))
            .child(div().flex_1().child(t(lang, "col_name")))
            .when(ranked, |d| {
                d.child(div().flex_none().w(px(44.0)).child("%"))
            })
            .child(div().flex_none().w(px(64.0)).child(t(lang, "col_type")))
            .child(div().flex_none().w(px(130.0)).child(t(lang, "instrument")))
            .child(div().flex_none().w(px(44.0)).child("BPM"))
            .child(div().flex_none().w(px(40.0)).child(t(lang, "key")))
            .child(
                div()
                    .flex_none()
                    .w(px(56.0))
                    .whitespace_nowrap()
                    .child(t(lang, "col_len")),
            )
            .child(div().flex_none().w(px(24.0)))
    }

    fn list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        uniform_list(
            "samples",
            self.rows.len(),
            cx.processor(|this, range: std::ops::Range<usize>, _window, cx| {
                range
                    .map(|ix| this.render_row(ix, cx).into_any_element())
                    .collect::<Vec<AnyElement>>()
            }),
        )
        .track_scroll(&self.scroll)
        .flex_1()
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
            _ => TEXT,
        };
        let inst = row
            .instrument
            .as_deref()
            .map(|i| label(lang, i))
            .unwrap_or_default();
        // Scores show relative to the best match, since raw similarity
        // between a phrase and a sound is small even for a good match.
        let best = self.scores.values().copied().fold(f32::MIN, f32::max);
        let score = self
            .scores
            .get(&id)
            .map(|s| if best > 0.0 { s / best } else { 0.0 });
        div()
            .id(("row", id as u64))
            .w_full()
            .h(px(30.0))
            .px_3()
            .flex()
            .items_center()
            .gap_2()
            .text_sm()
            .cursor_pointer()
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
                    .id(("fav", id as u64))
                    .flex_none()
                    .w(px(18.0))
                    .text_color(if row.favorite { rgb(STAR) } else { rgb(FAINT) })
                    .child(if row.favorite { "★" } else { "☆" })
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.toggle_favorite(id, cx)
                        }),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_baseline()
                    .gap_2()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(
                        div()
                            .flex_none()
                            .when(playing, |d| d.text_color(rgb(0xc4b5fd)))
                            .child(if playing {
                                format!("▶ {}", row.name)
                            } else {
                                row.name.clone()
                            }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(FAINT))
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(row.folder.clone()),
                    ),
            )
            .when_some(score, |d, s| {
                d.child(
                    div()
                        .flex_none()
                        .w(px(44.0))
                        .text_xs()
                        .text_color(rgb(AI))
                        .child(format!("{:.0}", (s.clamp(0.0, 1.0)) * 100.0)),
                )
            })
            .when(score.is_none() && !self.scores.is_empty(), |d| {
                d.child(div().flex_none().w(px(44.0)))
            })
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
                    .w(px(130.0))
                    .text_xs()
                    .text_color(rgb(inst_color))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(inst),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(44.0))
                    .text_xs()
                    .text_color(rgb(DIM))
                    .child(row.bpm.map(|b| format!("{b:.0}")).unwrap_or_default()),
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
                    .w(px(48.0))
                    .text_xs()
                    .text_color(rgb(DIM))
                    .child(duration_text(row.duration)),
            )
            .child(
                div()
                    .id(("sim", id as u64))
                    .flex_none()
                    .w(px(24.0))
                    .text_color(rgb(FAINT))
                    .hover(|s| s.text_color(rgb(AI)))
                    .child("≈")
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.find_similar(id, cx)),
                    ),
            )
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
            .h(px(96.0))
            .rounded_md()
            .bg(rgb(0x101013))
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
                                rgba(0x7c3aed55),
                            ));
                        }
                        let n = peaks.len().max(1);
                        let bw = w / n as f32;
                        let played = progress.map(|p| (p * n as f32) as usize);
                        for (i, (lo, hi)) in peaks.iter().enumerate() {
                            let top = y0 + h / 2.0 - hi * h / 2.0;
                            let bottom = y0 + h / 2.0 - lo * h / 2.0;
                            let color = if played.is_some_and(|p| i <= p) {
                                rgb(0xc4b5fd)
                            } else {
                                rgb(0x6d6d78)
                            };
                            window.paint_quad(fill(
                                rect(x0 + i as f32 * bw, top, bw * 0.85, bottom - top),
                                color,
                            ));
                        }
                        if let Some(p) = progress {
                            window.paint_quad(fill(rect(x0 + p * w, y0, 1.5, h), rgb(0xffffff)));
                        }
                    },
                )
                .size_full(),
            )
    }

    fn detail(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let row = self.selected_row()?.clone();
        let lang = self.lang;
        let id = row.id;
        let in_collections = self.lib.collections_of(id).unwrap_or_default();
        let analysis = self.lib.analysis(id).ok().flatten();

        let mut actions = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(
                button(
                    "d-play",
                    if self.player.is_playing() && self.playing == Some(id) {
                        "■"
                    } else {
                        "▶"
                    },
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_play(cx))),
            )
            .child(
                button(
                    "d-fav",
                    if row.favorite {
                        t(lang, "unfavorite")
                    } else {
                        t(lang, "favorite")
                    },
                )
                .on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_favorite(id, cx)),
                ),
            )
            .child(
                button("d-sim", format!("≈ {}", t(lang, "similar"))).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.find_similar(id, cx)),
                ),
            )
            .child({
                let path = row.path.clone();
                button("d-reveal", t(lang, "show_in_folder"))
                    .on_click(move |_, _, cx| cx.reveal_path(&path))
            });
        let prepared_here = self.prepared.as_ref().is_some_and(|p| p.id == id);
        if prepared_here {
            let text = if self.selection.is_some() {
                t(lang, "drag_segment")
            } else {
                t(lang, "drag_adjusted")
            };
            actions = actions.child(
                div()
                    .id("d-handle")
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .bg(rgb(ACCENT))
                    .text_xs()
                    .text_color(rgb(0xffffff))
                    .cursor_grab()
                    .child(format!("⇱ {text}"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.handle_pressed(cx)
                        }),
                    ),
            );
        } else {
            actions = actions.child(
                div()
                    .text_xs()
                    .text_color(rgb(FAINT))
                    .child(t(lang, "select_hint")),
            );
        }

        let left = div()
            .flex_1()
            .flex()
            .flex_col()
            .gap_2()
            .child(self.waveform(cx))
            .child(actions);

        let field = |name: &'static str, value: String| {
            div()
                .flex()
                .gap_2()
                .text_xs()
                .child(div().w(px(84.0)).text_color(rgb(FAINT)).child(name))
                .child(div().text_color(rgb(TEXT)).child(value))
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
        let labelled = |key: &'static str, text: String, src: String, field_id: &'static str| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_xs()
                .child(div().w(px(84.0)).text_color(rgb(FAINT)).child(t(lang, key)))
                .child(div().child(text))
                .child(div().text_color(rgb(FAINT)).child(src))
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

        let mut info = div()
            .w(px(360.0))
            .flex_none()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(row.name.clone()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(FAINT))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(row.path.display().to_string()),
            )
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
                    .items_center()
                    .gap_1()
                    .text_xs()
                    .child(
                        div()
                            .w(px(84.0))
                            .text_color(rgb(FAINT))
                            .child(t(lang, "col_type")),
                    )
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
            );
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
        info = info.child(field(t(lang, "col_bpm_key"), facts.join(" · ")));
        if let Some(a) = analysis {
            info = info.child(field(
                t(lang, "loudness"),
                format!(
                    "{:.1} LUFS · {} {:.0} Hz",
                    a.loudness_lufs,
                    t(lang, "brightness"),
                    a.brightness_hz
                ),
            ));
        }
        if !self.collections.is_empty() {
            let mut colls = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1()
                .text_xs()
                .child(
                    div()
                        .w(px(84.0))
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

        let mut panel = div()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(rgb(BORDER))
            .bg(rgb(PANEL))
            .child(div().flex().gap_4().p_3().child(left).child(info));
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
        if let Some((_, found)) = self.scanning {
            progress.push(format!("{} {found}…", t(lang, "scanning")));
        }
        if let ModelState::Downloading(done, total) = self.model {
            progress.push(download_text(lang, done, total));
        }
        if s.files > 0 {
            if s.analyzed < s.files {
                progress.push(format!(
                    "{} {}/{}",
                    t(lang, "analyzing"),
                    s.analyzed,
                    s.files
                ));
            }
            if self.model == ModelState::Ready && s.embedded < s.files {
                progress.push(format!(
                    "{} {}/{}",
                    t(lang, "listening"),
                    s.embedded,
                    s.files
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
                                .bg(rgb(0x101013))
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
                        .child(button(("rm-coll", cid as u64), "✕").on_click(cx.listener(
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
            .bg(rgba(0x00000099))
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
        let body = if self.rows.is_empty() {
            self.empty(cx).into_any_element()
        } else {
            self.list(cx).into_any_element()
        };
        let main = div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(self.filters(cx))
            .children(self.mode_banner(cx))
            .when(!self.rows.is_empty(), |d| d.child(self.list_header()))
            .child(body)
            .children(self.detail(cx));
        div()
            .id("browser")
            .key_context("Browser")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG))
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
            .child(self.top_bar(cx))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .overflow_hidden()
                    .child(self.sidebar(window, cx))
                    .child(main),
            )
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
