// No console window behind the app in Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! Phase 0 test of the Soundcrate window, built on GPUI.
//!
//! It answers three questions before the real app is built:
//! - does a GPUI window list a big sample folder smoothly;
//! - does a click start the sound right away;
//! - can a sample be dragged out of the window into Ableton Live and FL Studio.
//!
//! Run it with a folder: `soundcrate-desktop ~/Samples`, or pick one in the window.

mod audio;
mod drag_out;
mod scan;

use std::path::PathBuf;
use std::time::Instant;

use gpui::{
    App, Bounds, Context, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent,
    PathPromptOptions, Pixels, Point, SharedString, TitlebarOptions, Window, WindowBounds,
    WindowOptions, div, prelude::*, px, rgb, size, uniform_list,
};

use audio::Audio;
use scan::Sample;

/// How far the pointer moves with the button down before a click becomes a drag.
const DRAG_START: f32 = 6.0;

const BG: u32 = 0x17171a;
const PANEL: u32 = 0x202024;
const ROW_HOVER: u32 = 0x2a2a30;
const ROW_PLAYING: u32 = 0x3b2a63;
const TEXT: u32 = 0xe8e8ec;
const DIM: u32 = 0x8b8b94;
const ACCENT: u32 = 0x7c3aed;

pub struct Browser {
    folder: Option<PathBuf>,
    files: Vec<Sample>,
    status: SharedString,
    scanning: bool,
    /// The row under the pointer when the left button went down, and where.
    press: Option<(usize, Point<Pixels>)>,
    playing: Option<usize>,
    audio: Audio,
}

impl Browser {
    fn new(folder: Option<PathBuf>, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            folder: None,
            files: Vec::new(),
            status: "Escolha uma pasta de samples pra começar.".into(),
            scanning: false,
            press: None,
            playing: None,
            audio: Audio::default(),
        };
        if let Some(folder) = folder {
            this.load_folder(folder, cx);
        }
        this
    }

    fn pick_folder(&mut self, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Usar esta pasta".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = answer.await
                && let Some(folder) = paths.pop()
            {
                this.update(cx, |this, cx| this.load_folder(folder, cx))
                    .ok();
            }
        })
        .detach();
    }

    fn load_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        // Absolute, because a dragged file has to be.
        let folder = std::path::absolute(&folder).unwrap_or(folder);
        self.status = format!("Lendo {}…", folder.display()).into();
        self.folder = Some(folder.clone());
        self.files.clear();
        self.playing = None;
        self.scanning = true;
        cx.notify();
        let task = cx.background_spawn(async move {
            let started = Instant::now();
            let files = scan::audio_files(&folder);
            (files, started.elapsed())
        });
        cx.spawn(async move |this, cx| {
            let (files, took) = task.await;
            this.update(cx, |this, cx| {
                this.status = format!(
                    "{} samples encontrados em {} ms. Clique pra ouvir, arraste pra DAW.",
                    files.len(),
                    took.as_millis()
                )
                .into();
                this.files = files;
                this.scanning = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn pressed(&mut self, ix: usize, event: &MouseDownEvent, cx: &mut Context<Self>) {
        self.press = Some((ix, event.position));
        self.play(ix, cx);
    }

    fn play(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(sample) = self.files.get(ix) else {
            return;
        };
        let started = Instant::now();
        self.status = match self.audio.play(&sample.path) {
            Ok(()) => {
                self.playing = Some(ix);
                format!(
                    "Tocando {} (pronto em {:.1} ms)",
                    sample.name,
                    started.elapsed().as_secs_f64() * 1000.0
                )
            }
            Err(err) => {
                self.playing = None;
                format!("Não consegui tocar {}: {err}", sample.name)
            }
        }
        .into();
        cx.notify();
    }

    fn mouse_moved(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some((ix, start)) = self.press else {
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
        let Some(sample) = self.files.get(ix).cloned() else {
            return;
        };
        drag_out::start(sample, window, cx);
    }

    pub fn set_status(&mut self, status: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.status = status.into();
        cx.notify();
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let folder: SharedString = match &self.folder {
            Some(folder) => folder.display().to_string().into(),
            None => "Nenhuma pasta escolhida".into(),
        };
        div()
            .flex()
            .items_center()
            .gap_3()
            .px_4()
            .py_3()
            .bg(rgb(PANEL))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child("Soundcrate"),
            )
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .text_color(rgb(DIM))
                    .child(folder),
            )
            .child(
                div()
                    .id("pick-folder")
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .bg(rgb(ACCENT))
                    .text_color(rgb(0xffffff))
                    .cursor_pointer()
                    .hover(|style| style.opacity(0.85))
                    .child("Escolher pasta")
                    .on_click(cx.listener(|this, _, _, cx| this.pick_folder(cx))),
            )
    }

    fn list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.files.len();
        uniform_list(
            "samples",
            count,
            cx.processor(|this, range: std::ops::Range<usize>, _window, cx| {
                range
                    .map(|ix| {
                        let sample = &this.files[ix];
                        let playing = this.playing == Some(ix);
                        div()
                            .id(ix)
                            .w_full()
                            .h(px(30.0))
                            .px_4()
                            .flex()
                            .items_center()
                            .gap_3()
                            .cursor_pointer()
                            .when(playing, |row| row.bg(rgb(ROW_PLAYING)))
                            .when(!playing, |row| row.hover(|style| style.bg(rgb(ROW_HOVER))))
                            .child(
                                div()
                                    .w(px(46.0))
                                    .text_xs()
                                    .text_color(rgb(DIM))
                                    .child(sample.kind.clone()),
                            )
                            .child(div().text_color(rgb(TEXT)).child(sample.name.clone()))
                            .child(
                                div()
                                    .flex_1()
                                    .overflow_hidden()
                                    .text_xs()
                                    .text_color(rgb(DIM))
                                    .child(sample.folder.clone()),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                    this.pressed(ix, event, cx)
                                }),
                            )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1()
    }

    fn empty(&self) -> impl IntoElement {
        let text = if self.scanning {
            "Procurando arquivos de áudio…"
        } else if self.folder.is_some() {
            "Nenhum arquivo de áudio nessa pasta."
        } else {
            "Escolha a pasta onde ficam seus samples."
        };
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .text_color(rgb(DIM))
            .child(text)
    }
}

impl Render for Browser {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = if self.files.is_empty() {
            self.empty().into_any_element()
        } else {
            self.list(cx).into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .text_sm()
            .on_mouse_move(cx.listener(Self::mouse_moved))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.press = None),
            )
            .child(self.header(cx))
            .child(body)
            .child(
                div()
                    .px_4()
                    .py_2()
                    .bg(rgb(PANEL))
                    .text_xs()
                    .text_color(rgb(DIM))
                    .child(self.status.clone()),
            )
    }
}

fn main() {
    let folder = std::env::args_os().nth(1).map(PathBuf::from);
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(900.0), px(640.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Soundcrate (fase 0)".into()),
                ..Default::default()
            }),
            window_min_size: Some(size(px(520.0), px(360.0))),
            app_id: Some("soundcrate".into()),
            ..Default::default()
        };
        cx.open_window(options, move |_, cx| cx.new(|cx| Browser::new(folder, cx)))
            .detach();
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}
