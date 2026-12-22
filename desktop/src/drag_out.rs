//! Drags a sample out of the window as a file, the way Finder and Explorer do,
//! so a DAW takes it like any file dropped from the desktop.
//!
//! GPUI only receives drops, so the drag itself goes through the `drag` crate.
//! - macOS: the drag session has to start inside the mouse event, so it starts
//!   right here. It returns at once and the result comes back later.
//! - Windows: `DoDragDrop` runs its own loop until the drop, and GPUI's window
//!   keeps getting messages meanwhile. It is started from a task, outside the
//!   app's state, so those messages can update the window safely.
//! - Linux: not done yet. The file's path goes to the clipboard instead.

use std::path::PathBuf;

use gpui::{Context, Window};

use crate::Browser;

/// How a drag ended, for the status line.
pub enum Outcome {
    Dropped,
    Cancelled,
    Unknown,
    Failed(String),
    /// Linux: the path was copied instead.
    Copied,
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
const ICON: &[u8] = include_bytes!("../assets/drag.png");

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn describe(result: Option<drag::DragResult>) -> Outcome {
    match result {
        Some(drag::DragResult::Dropped) => Outcome::Dropped,
        Some(drag::DragResult::Cancel) => Outcome::Cancelled,
        None => Outcome::Unknown,
    }
}

#[cfg(target_os = "macos")]
pub fn start(paths: Vec<PathBuf>, name: String, window: &mut Window, cx: &mut Context<Browser>) {
    use std::sync::Mutex;

    let (tx, rx) = futures::channel::oneshot::channel();
    let tx = Mutex::new(Some(tx));
    let started = drag::start_drag(
        &*window,
        drag::DragItem::Files(paths.clone()),
        drag::Image::Raw(ICON.to_vec()),
        move |result, _| {
            if let Some(tx) = tx.lock().ok().and_then(|mut tx| tx.take()) {
                let _ = tx.send(result);
            }
        },
        drag::Options::default(),
    );
    match started {
        Ok(()) => {
            cx.notify();
            cx.spawn(async move |this, cx| {
                let result = rx.await.ok();
                this.update(cx, |this, cx| {
                    this.drag_finished(&name, describe(result), cx)
                })
                .ok();
            })
            .detach();
        }
        Err(err) => {
            let outcome = Outcome::Failed(err.to_string());
            cx.defer_in(window, move |this, _, cx| {
                this.drag_finished(&name, outcome, cx)
            });
        }
    }
}

#[cfg(target_os = "windows")]
pub fn start(paths: Vec<PathBuf>, name: String, window: &mut Window, cx: &mut Context<Browser>) {
    use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, WindowHandle};
    use std::sync::{Arc, Mutex};

    /// The window's handle, carried out of GPUI's borrow into the task.
    struct Handle(RawWindowHandle);
    impl HasWindowHandle for Handle {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            // The window outlives the drag: the drag runs inside its message loop.
            Ok(unsafe { WindowHandle::borrow_raw(self.0) })
        }
    }

    let raw = match window.window_handle() {
        Ok(handle) => handle.as_raw(),
        Err(err) => {
            let outcome = Outcome::Failed(err.to_string());
            cx.defer_in(window, move |this, _, cx| {
                this.drag_finished(&name, outcome, cx)
            });
            return;
        }
    };
    cx.spawn(async move |this, cx| {
        let result = Arc::new(Mutex::new(None));
        let seen = result.clone();
        let started = drag::start_drag(
            &Handle(raw),
            drag::DragItem::Files(paths.clone()),
            drag::Image::Raw(ICON.to_vec()),
            move |dropped, _| {
                if let Ok(mut seen) = seen.lock() {
                    *seen = Some(dropped);
                }
            },
            drag::Options::default(),
        );
        let outcome = match started {
            Ok(()) => describe(result.lock().ok().and_then(|mut r| r.take())),
            Err(err) => Outcome::Failed(err.to_string()),
        };
        this.update(cx, |this, cx| this.drag_finished(&name, outcome, cx))
            .ok();
    })
    .detach();
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn start(paths: Vec<PathBuf>, name: String, window: &mut Window, cx: &mut Context<Browser>) {
    let text = paths
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
    cx.defer_in(window, move |this, _, cx| {
        this.drag_finished(&name, Outcome::Copied, cx)
    });
}
