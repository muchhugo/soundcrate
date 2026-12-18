//! Whether the computer runs on its battery, so the library's analysis can
//! wait for the charger.

/// True when the computer is known to run on battery right now. Desktops,
/// and systems where it can't be told, count as plugged in.
pub fn on_battery() -> bool {
    imp::on_battery()
}

#[cfg(target_os = "macos")]
mod imp {
    pub fn on_battery() -> bool {
        // "Now drawing from 'Battery Power'" on the first line.
        std::process::Command::new("pmset")
            .args(["-g", "ps"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .is_some_and(|s| {
                s.lines()
                    .next()
                    .is_some_and(|l| l.contains("Battery Power"))
            })
    }
}

#[cfg(target_os = "windows")]
mod imp {
    #[repr(C)]
    #[derive(Default)]
    struct SystemPowerStatus {
        ac_line_status: u8,
        battery_flag: u8,
        battery_life_percent: u8,
        system_status_flag: u8,
        battery_life_time: u32,
        battery_full_life_time: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
    }

    pub fn on_battery() -> bool {
        let mut s = SystemPowerStatus::default();
        // SAFETY: the struct has the layout of SYSTEM_POWER_STATUS and lives
        // for the whole call.
        let ok = unsafe { GetSystemPowerStatus(&mut s) } != 0;
        // 0 is "offline": on battery. 1 is plugged in, 255 unknown.
        ok && s.ac_line_status == 0
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod imp {
    pub fn on_battery() -> bool {
        // Plugged in when any mains supply says so; on battery only when
        // there is a battery and no mains supply is online.
        let Ok(dir) = std::fs::read_dir("/sys/class/power_supply") else {
            return false;
        };
        let mut battery = false;
        for e in dir.flatten() {
            let p = e.path();
            let kind = std::fs::read_to_string(p.join("type")).unwrap_or_default();
            match kind.trim() {
                "Mains" | "USB" => {
                    if std::fs::read_to_string(p.join("online")).is_ok_and(|s| s.trim() == "1") {
                        return false;
                    }
                }
                "Battery" => battery = true,
                _ => {}
            }
        }
        battery
    }
}
