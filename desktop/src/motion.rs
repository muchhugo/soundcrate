//! Apply the desktop's accessibility setting to GPUI's nonessential animations.

use gpui::App;
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
use std::time::Duration;

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
const REFRESH_INTERVAL: Duration = Duration::from_secs(1);

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn install(cx: &mut App) {
    cx.set_reduce_motion(native_preference());
    cx.spawn(async |cx| {
        loop {
            cx.background_executor().timer(REFRESH_INTERVAL).await;
            let reduce = native_preference();
            cx.update(|cx| cx.set_reduce_motion(reduce));
        }
    })
    .detach();
}

#[cfg(target_os = "macos")]
fn native_preference() -> bool {
    // Called on GPUI's main thread, as required by AppKit.
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

#[cfg(target_os = "windows")]
fn native_preference() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };
    let mut enabled = 0_i32;
    // SAFETY: This read-only action expects a writable pointer to a BOOL (i32).
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0)
    };
    ok != 0 && enabled == 0
}

#[cfg(target_os = "linux")]
pub fn install(cx: &mut App) {
    // Don't animate while the async desktop preference is still unknown.
    cx.set_reduce_motion(true);
    cx.spawn(async |cx| {
        use ashpd::desktop::settings::{ReducedMotion, Settings};
        use futures::{StreamExt as _, pin_mut};

        if let Ok(settings) = Settings::new().await {
            // Subscribe before reading to avoid missing changes during startup.
            let changes = settings.receive_reduced_motion_changed().await;
            if let Ok(preference) = settings.reduced_motion().await {
                cx.update(|cx| cx.set_reduce_motion(preference == ReducedMotion::ReducedMotion));
                if let Ok(changes) = changes {
                    pin_mut!(changes);
                    while let Some(preference) = changes.next().await {
                        cx.update(|cx| {
                            cx.set_reduce_motion(preference == ReducedMotion::ReducedMotion)
                        });
                    }
                }
                // If subscriptions are unavailable, don't replace a valid
                // standardized preference with the desktop-specific fallback.
                loop {
                    cx.background_executor().timer(REFRESH_INTERVAL).await;
                    let Ok(preference) = settings.reduced_motion().await else {
                        break;
                    };
                    cx.update(|cx| {
                        cx.set_reduce_motion(preference == ReducedMotion::ReducedMotion)
                    });
                }
            }
        }

        // Older portal backends may not export reduced-motion. Read the older
        // desktop-specific settings away from the UI thread instead.
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        let kde = desktop
            .split(':')
            .any(|name| name.eq_ignore_ascii_case("kde"));
        let gnome = desktop
            .split(':')
            .any(|name| name.eq_ignore_ascii_case("gnome"));
        if !kde && !gnome {
            cx.update(|cx| cx.set_reduce_motion(false));
            return;
        }
        loop {
            let reduce = cx
                .background_executor()
                .spawn(async move { legacy_linux_preference(kde) })
                .await;
            cx.update(|cx| cx.set_reduce_motion(reduce));
            // Launching external compatibility tools is more expensive than
            // polling the native APIs or a live portal connection.
            cx.background_executor().timer(Duration::from_secs(5)).await;
        }
    })
    .detach();
}

#[cfg(target_os = "linux")]
fn legacy_linux_preference(kde: bool) -> bool {
    fn read(program: &str, args: &[&str]) -> Option<String> {
        let output = std::process::Command::new(program)
            .args(args)
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
    }
    if kde {
        let args = [
            "--file",
            "kdeglobals",
            "--group",
            "KDE",
            "--key",
            "AnimationDurationFactor",
        ];
        read("kreadconfig6", &args)
            .or_else(|| read("kreadconfig5", &args))
            .and_then(|s| s.trim().parse::<f64>().ok())
            == Some(0.0)
    } else {
        read(
            "gsettings",
            &["get", "org.gnome.desktop.interface", "enable-animations"],
        )
        .is_some_and(|s| s.trim() == "false")
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn install(_cx: &mut App) {}
