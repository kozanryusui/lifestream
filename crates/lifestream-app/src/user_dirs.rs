//! Resolves the per-user directories that hold preferences and saves.
//!
//! | Platform | Configuration | Data |
//! | --- | --- | --- |
//! | Linux and other Unix | `$XDG_CONFIG_HOME` or `~/.config` | `$XDG_DATA_HOME` or `~/.local/share` |
//! | macOS | `~/Library/Application Support` | `~/Library/Application Support` |
//! | Windows | `%APPDATA%` | `%APPDATA%` |
//!
//! Both functions append `lifestream` to the base directory. They return
//! `None` when the environment names no base directory; callers then fall back
//! to the working directory.

use std::env;
use std::path::PathBuf;

/// Name of the application folder below the base directories.
const APPLICATION: &str = "lifestream";

/// Returns the directory of the application preferences.
pub fn config_dir() -> Option<PathBuf> {
    base_dir("XDG_CONFIG_HOME", ".config").map(|base| base.join(APPLICATION))
}

/// Returns the directory of the application data, such as native saves.
pub fn data_dir() -> Option<PathBuf> {
    base_dir("XDG_DATA_HOME", ".local/share").map(|base| base.join(APPLICATION))
}

/// Returns the platform base directory; `xdg_variable` and `home_fallback` apply on Linux and other Unix systems.
fn base_dir(xdg_variable: &str, home_fallback: &str) -> Option<PathBuf> {
    if cfg!(windows) {
        return env::var_os("APPDATA").map(PathBuf::from);
    }
    let home = env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return home.map(|home| home.join("Library/Application Support"));
    }
    env::var_os(xdg_variable)
        .map(PathBuf::from)
        .or_else(|| home.map(|home| home.join(home_fallback)))
}
