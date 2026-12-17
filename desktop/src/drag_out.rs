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

use gpui::{Context, Window};

use crate::Browser;
use crate::scan::Sample;

#[cfg(any(target_os = "macos", target_os = "windows"))]
const ICON: &[u8] = include_bytes!("../assets/drag.png");

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn describe(name: &str, result: Option<drag::DragResult>) -> String {
    match result {
        Some(drag::DragResult::Dropped) => format!("{name} foi solto em outro app."),
        Some(drag::DragResult::Cancel) => format!("Arrastar {name} foi cancelado."),
        None => format!("Arrastou {name}, sem resposta de onde foi solto."),
    }
}

#[cfg(target_os = "macos")]
pub fn start(sample: Sample, window: &mut Window, cx: &mut Context<Browser>) {
    use std::sync::Mutex;

    let name = sample.name.to_string();
    let (tx, rx) = futures::channel::oneshot::channel();
    let tx = Mutex::new(Some(tx));
    let started = drag::start_drag(
        &*window,
        drag::DragItem::Files(vec![sample.path.clone()]),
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
                this.update(cx, |this, cx| this.set_status(describe(&name, result), cx))
                    .ok();
            })
            .detach();
        }
        Err(err) => {
            let status = format!("Não deu pra arrastar {name}: {err}");
            cx.defer_in(window, move |this, _, cx| this.set_status(status, cx));
        }
    }
}

#[cfg(target_os = "windows")]
pub fn start(sample: Sample, window: &mut Window, cx: &mut Context<Browser>) {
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

    let name = sample.name.to_string();
    let raw = match window.window_handle() {
        Ok(handle) => handle.as_raw(),
        Err(err) => {
            let status = format!("Não deu pra arrastar {name}: {err}");
            cx.defer_in(window, move |this, _, cx| this.set_status(status, cx));
            return;
        }
    };
    cx.spawn(async move |this, cx| {
        let result = Arc::new(Mutex::new(None));
        let seen = result.clone();
        let started = drag::start_drag(
            &Handle(raw),
            drag::DragItem::Files(vec![sample.path.clone()]),
            drag::Image::Raw(ICON.to_vec()),
            move |dropped, _| {
                if let Ok(mut seen) = seen.lock() {
                    *seen = Some(dropped);
                }
            },
            drag::Options::default(),
        );
        let status = match started {
            Ok(()) => describe(&name, result.lock().ok().and_then(|mut r| r.take())),
            Err(err) => format!("Não deu pra arrastar {name}: {err}"),
        };
        this.update(cx, |this, cx| this.set_status(status, cx)).ok();
    })
    .detach();
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn start(sample: Sample, window: &mut Window, cx: &mut Context<Browser>) {
    let path = sample.path.display().to_string();
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(path));
    let status = format!(
        "Arrastar pra fora ainda não funciona no Linux. O caminho de {} foi copiado.",
        sample.name
    );
    cx.defer_in(window, move |this, _, cx| this.set_status(status, cx));
}
