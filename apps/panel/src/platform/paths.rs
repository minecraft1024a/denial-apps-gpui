//! Paths for Denial Panel's own files, following the XDG Base Directory
//! Specification. `XDG_*` entries that are empty or relative are ignored,
//! as the specification requires.

use std::path::{Path, PathBuf};

fn absolute_env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

fn env_dirs(name: &str, fallback: &[&str]) -> Vec<PathBuf> {
    match std::env::var_os(name) {
        Some(value) if !value.is_empty() => {
            let dirs: Vec<PathBuf> = std::env::split_paths(&value)
                .filter(|path| path.is_absolute())
                .collect();
            if dirs.is_empty() {
                fallback.iter().map(PathBuf::from).collect()
            } else {
                dirs
            }
        }
        _ => fallback.iter().map(PathBuf::from).collect(),
    }
}

/// `$XDG_DATA_HOME`, else `~/.local/share`.
pub fn data_home() -> PathBuf {
    absolute_env("XDG_DATA_HOME")
        .or_else(|| home().map(|home| home.join(".local/share")))
        .unwrap_or_else(|| PathBuf::from(".local/share"))
}

/// `$XDG_STATE_HOME`, else `~/.local/state`.
pub fn state_home() -> PathBuf {
    absolute_env("XDG_STATE_HOME")
        .or_else(|| home().map(|home| home.join(".local/state")))
        .unwrap_or_else(|| PathBuf::from(".local/state"))
}

/// `$XDG_CACHE_HOME`, else `~/.cache`.
pub fn cache_home() -> PathBuf {
    absolute_env("XDG_CACHE_HOME")
        .or_else(|| home().map(|home| home.join(".cache")))
        .unwrap_or_else(|| PathBuf::from(".cache"))
}

/// `$HOME` when it is an absolute path.
pub fn home_dir() -> Option<PathBuf> {
    home()
}

/// `$XDG_CONFIG_HOME`, else `~/.config`.
pub fn config_home() -> PathBuf {
    absolute_env("XDG_CONFIG_HOME")
        .or_else(|| home().map(|home| home.join(".config")))
        .unwrap_or_else(|| PathBuf::from(".config"))
}

/// `$XDG_CONFIG_DIRS`, else `/etc/xdg`.
pub fn config_dirs() -> Vec<PathBuf> {
    env_dirs("XDG_CONFIG_DIRS", &["/etc/xdg"])
}

/// `$XDG_DATA_DIRS`, else `/usr/local/share:/usr/share`.
pub fn data_dirs() -> Vec<PathBuf> {
    env_dirs("XDG_DATA_DIRS", &["/usr/local/share", "/usr/share"])
}

pub fn extensions_dir(data_home: &Path) -> PathBuf {
    data_home.join("denial-panel").join("extensions")
}

pub fn user_config_path() -> PathBuf {
    config_home().join("denial-panel").join("config.toml")
}

pub fn system_config_paths() -> Vec<PathBuf> {
    config_dirs()
        .into_iter()
        .map(|dir| dir.join("denial-panel").join("config.toml"))
        .collect()
}

pub fn values_path() -> PathBuf {
    config_home().join("denial-panel").join("values.json")
}

/// Per-extension state directory:
/// `$XDG_STATE_HOME/denial-panel/extensions/<id>`.
pub fn extension_state_dir(id: &str) -> PathBuf {
    state_home()
        .join("denial-panel")
        .join("extensions")
        .join(id)
}

/// Per-extension script storage file.
pub fn script_state_path(id: &str) -> PathBuf {
    extension_state_dir(id).join("state.json")
}

/// Per-extension script log file.
pub fn script_log_path(id: &str) -> PathBuf {
    extension_state_dir(id).join("script.log")
}
