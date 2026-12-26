pub mod config;
pub mod headless;
pub mod i18n;
pub mod server;
pub mod ui;

use std::path::{Path, PathBuf};

/// Detect whether a graphical desktop environment is likely available.
/// On Linux/BSD, requires DISPLAY or WAYLAND_DISPLAY.
/// On Windows and macOS, assumes desktop is available unless SSH/headless override is set.
pub fn has_desktop_environment() -> bool {
    if std::env::var("SOULSHALE_NOGUI")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        return false;
    }

    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        true
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        std::env::var("DISPLAY")
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
            || std::env::var("WAYLAND_DISPLAY")
                .map(|v| !v.trim().is_empty())
                .unwrap_or(false)
    }
}

/// Resolve the Soulshale server executable path given optional explicit path and working directory.
pub fn resolve_server_binary(explicit: Option<&Path>, working_dir: &Path) -> PathBuf {
    if let Some(p) = explicit {
        return p.to_path_buf();
    }

    let bin_name = if cfg!(windows) {
        "soulshale.exe"
    } else {
        "soulshale"
    };

    let in_workdir = working_dir.join(bin_name);
    if in_workdir.is_file() {
        return in_workdir;
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let sibling = parent.join(bin_name);
            if sibling.is_file() {
                return sibling;
            }
        }
    }

    in_workdir
}
