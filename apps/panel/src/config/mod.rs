//! Denial Panel's own configuration, bound to `config.schema.json`.
//!
//! Priority from low to high: built-in defaults, the first system file under
//! `$XDG_CONFIG_DIRS/denial-panel/config.toml`, the user's file at
//! `$XDG_CONFIG_HOME/denial-panel/config.toml`, `DENIAL_PANEL_*` environment
//! variables and `--set` overrides. Invalid values fall back to the value
//! from the layer below and are reported as warnings. Unknown keys are kept
//! in [`Config::unknown`] and reported, never silently dropped.

use std::path::{Path, PathBuf};

use toml::Value as TomlValue;

use crate::platform::manifest::validate_extension_id;

pub const SCHEMA_VERSION: u32 = 1;
pub const MIN_SIDEBAR_WIDTH: f64 = 240.0;
pub const MAX_SIDEBAR_WIDTH: f64 = 480.0;
pub const MIN_ACTION_TIMEOUT: u64 = 1;
pub const MAX_ACTION_TIMEOUT: u64 = 600;
pub const MIN_SCRIPT_TIMEOUT: u64 = 1;
pub const MAX_SCRIPT_TIMEOUT: u64 = 120;
pub const MAX_HIDDEN_EXTENSIONS: usize = 256;

#[derive(Clone, Debug, PartialEq)]
pub struct Extensions {
    /// Whether extensions installed under `$XDG_DATA_DIRS` are shown.
    pub show_system: bool,
    /// Extension ids the user chose to hide.
    pub hidden: Vec<String>,
}

impl Default for Extensions {
    fn default() -> Self {
        Self {
            show_system: true,
            hidden: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Actions {
    /// How long an extension action may run before it is killed.
    pub timeout_seconds: u64,
}

impl Default for Actions {
    fn default() -> Self {
        Self {
            timeout_seconds: 30,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scripts {
    /// How long one script provider request (describe or handler) may run.
    pub timeout_seconds: u64,
}

impl Default for Scripts {
    fn default() -> Self {
        Self { timeout_seconds: 5 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ui {
    /// Width of the sidebar on wide windows, in logical pixels.
    pub sidebar_width: f64,
    /// Whether the sidebar shows an extension's version when it has one.
    pub show_versions: bool,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            sidebar_width: 320.0,
            show_versions: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub schema_version: u32,
    pub extensions: Extensions,
    pub actions: Actions,
    pub scripts: Scripts,
    pub ui: Ui,
    /// Keys this version does not know, with their dotted paths, kept so a
    /// later version can read them and the user can see a typo.
    pub unknown: toml::Table,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            extensions: Extensions::default(),
            actions: Actions::default(),
            scripts: Scripts::default(),
            ui: Ui::default(),
            unknown: toml::Table::new(),
        }
    }
}

impl Config {
    /// Whether an extension id is hidden by the user's configuration.
    pub fn is_hidden(&self, id: &str) -> bool {
        self.extensions.hidden.iter().any(|hidden| hidden == id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    /// The dotted key or value the warning is about, as written.
    pub path: String,
    /// What was done about it.
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Syntax(String),
    Shape(String),
    Version(u64),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Syntax(error) => write!(f, "not valid TOML: {error}"),
            Error::Shape(error) => write!(f, "not this schema: {error}"),
            Error::Version(version) => {
                write!(f, "schema_version {version} is not one this program reads")
            }
        }
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    File(PathBuf),
    Defaults,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    pub config: Config,
    pub source: Source,
    pub warnings: Vec<Warning>,
}

/// Reads and merges the configuration layers.
///
/// `system_paths` are tried in order and the first readable file is used;
/// `user_path` is optional. `env` supplies environment variables by name
/// (`DENIAL_PANEL_EXTENSIONS_SHOW_SYSTEM`, …). `overrides` are dotted
/// `key=value` pairs from `--set`, already split at the first `=`.
pub fn load(
    system_paths: &[PathBuf],
    user_path: Option<&Path>,
    env: impl Fn(&str) -> Option<String>,
    overrides: &[(String, String)],
) -> Loaded {
    let mut config = Config::default();
    let mut warnings = Vec::new();
    let mut source = Source::Defaults;

    for path in system_paths {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                if let Err(error) = apply_text(&mut config, &text, &mut warnings) {
                    warnings.push(Warning {
                        path: path.display().to_string(),
                        message: format!("{error}; ignoring this file"),
                    });
                } else {
                    source = Source::File(path.clone());
                }
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                warnings.push(Warning {
                    path: path.display().to_string(),
                    message: format!("could not read it ({error}); ignoring this file"),
                });
                break;
            }
        }
    }

    if let Some(path) = user_path {
        match std::fs::read_to_string(path) {
            Ok(text) => match apply_text(&mut config, &text, &mut warnings) {
                Ok(()) => source = Source::File(path.to_path_buf()),
                Err(error) => warnings.push(Warning {
                    path: path.display().to_string(),
                    message: format!("{error}; using the defaults and system values"),
                }),
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => warnings.push(Warning {
                path: path.display().to_string(),
                message: format!("could not read it ({error}); ignoring this file"),
            }),
        }
    }

    let env_overrides = [
        (
            "DENIAL_PANEL_EXTENSIONS_SHOW_SYSTEM",
            "extensions.show_system",
        ),
        ("DENIAL_PANEL_EXTENSIONS_HIDDEN", "extensions.hidden"),
        (
            "DENIAL_PANEL_ACTIONS_TIMEOUT_SECONDS",
            "actions.timeout_seconds",
        ),
        (
            "DENIAL_PANEL_SCRIPTS_TIMEOUT_SECONDS",
            "scripts.timeout_seconds",
        ),
        ("DENIAL_PANEL_UI_SIDEBAR_WIDTH", "ui.sidebar_width"),
        ("DENIAL_PANEL_UI_SHOW_VERSIONS", "ui.show_versions"),
    ];
    for (name, key) in env_overrides {
        if let Some(value) = env(name) {
            apply_override(
                &mut config,
                key,
                &value,
                &format!("environment {name}"),
                &mut warnings,
            );
        }
    }
    for (key, value) in overrides {
        apply_override(&mut config, key, value, "--set", &mut warnings);
    }

    Loaded {
        config,
        source,
        warnings,
    }
}

/// Loads from the current session's XDG paths.
pub fn load_current(overrides: &[(String, String)]) -> Loaded {
    load(
        &crate::platform::paths::system_config_paths(),
        Some(&crate::platform::paths::user_config_path()),
        |name| std::env::var(name).ok(),
        overrides,
    )
}

/// Parses a single TOML document and applies it over `config`.
pub fn apply_text(
    config: &mut Config,
    text: &str,
    warnings: &mut Vec<Warning>,
) -> Result<(), Error> {
    let table: toml::Table =
        toml::from_str(text).map_err(|error| Error::Syntax(error.to_string()))?;
    let version = match table.get("schema_version") {
        None => return Err(Error::Shape("schema_version is required".to_owned())),
        Some(value) => value
            .as_integer()
            .ok_or_else(|| Error::Shape("schema_version must be an integer".to_owned()))?,
    };
    if version != SCHEMA_VERSION as i64 {
        return Err(Error::Version(version.max(0) as u64));
    }

    let mut next = config.clone();
    apply_table(&mut next, &table, "", warnings);
    *config = next;
    Ok(())
}

fn apply_table(
    config: &mut Config,
    table: &toml::Table,
    prefix: &str,
    warnings: &mut Vec<Warning>,
) {
    for (key, value) in table {
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        match (prefix, key.as_str()) {
            ("", "schema_version") => {}
            ("", "extensions") => match value.as_table() {
                Some(section) => apply_extensions(config, section, &path, warnings),
                None => warn(warnings, &path, "must be a table; ignored"),
            },
            ("", "actions") => match value.as_table() {
                Some(section) => apply_actions(config, section, &path, warnings),
                None => warn(warnings, &path, "must be a table; ignored"),
            },
            ("", "scripts") => match value.as_table() {
                Some(section) => apply_scripts(config, section, &path, warnings),
                None => warn(warnings, &path, "must be a table; ignored"),
            },
            ("", "ui") => match value.as_table() {
                Some(section) => apply_ui(config, section, &path, warnings),
                None => warn(warnings, &path, "must be a table; ignored"),
            },
            ("", other) => {
                config.unknown.insert(other.to_owned(), value.clone());
                warn(warnings, &path, "unknown key; kept but ignored");
            }
            _ => {}
        }
    }
}

fn apply_extensions(
    config: &mut Config,
    section: &toml::Table,
    prefix: &str,
    warnings: &mut Vec<Warning>,
) {
    for (key, value) in section {
        let path = format!("{prefix}.{key}");
        match key.as_str() {
            "show_system" => match value.as_bool() {
                Some(on) => config.extensions.show_system = on,
                None => warn(warnings, &path, "must be a boolean; ignored"),
            },
            "hidden" => match value.as_array() {
                Some(array) => {
                    let mut hidden = Vec::with_capacity(array.len());
                    let mut valid = true;
                    if array.len() > MAX_HIDDEN_EXTENSIONS {
                        warn(
                            warnings,
                            &path,
                            &format!("may hold at most {MAX_HIDDEN_EXTENSIONS} entries; ignored"),
                        );
                        continue;
                    }
                    for (index, entry) in array.iter().enumerate() {
                        match entry.as_str() {
                            Some(id) if validate_extension_id(id).is_ok() => {
                                if !hidden.iter().any(|existing| existing == id) {
                                    hidden.push(id.to_owned());
                                }
                            }
                            _ => {
                                warn(
                                    warnings,
                                    &format!("{path}[{index}]"),
                                    "must be an extension id; ignored",
                                );
                                valid = false;
                            }
                        }
                    }
                    if valid {
                        config.extensions.hidden = hidden;
                    }
                }
                None => warn(
                    warnings,
                    &path,
                    "must be an array of extension ids; ignored",
                ),
            },
            other => warn(
                warnings,
                &path,
                &format!("unknown key {other:?}; kept but ignored"),
            ),
        }
    }
}

fn apply_actions(
    config: &mut Config,
    section: &toml::Table,
    prefix: &str,
    warnings: &mut Vec<Warning>,
) {
    for (key, value) in section {
        let path = format!("{prefix}.{key}");
        match key.as_str() {
            "timeout_seconds" => match value.as_integer() {
                Some(seconds)
                    if (MIN_ACTION_TIMEOUT as i64..=MAX_ACTION_TIMEOUT as i64)
                        .contains(&seconds) =>
                {
                    config.actions.timeout_seconds = seconds as u64
                }
                Some(_) => warn(
                    warnings,
                    &path,
                    &format!(
                        "must be between {MIN_ACTION_TIMEOUT} and {MAX_ACTION_TIMEOUT}; ignored"
                    ),
                ),
                None => warn(warnings, &path, "must be an integer; ignored"),
            },
            other => warn(
                warnings,
                &path,
                &format!("unknown key {other:?}; kept but ignored"),
            ),
        }
    }
}

fn apply_scripts(
    config: &mut Config,
    section: &toml::Table,
    prefix: &str,
    warnings: &mut Vec<Warning>,
) {
    for (key, value) in section {
        let path = format!("{prefix}.{key}");
        match key.as_str() {
            "timeout_seconds" => match value.as_integer() {
                Some(seconds)
                    if (MIN_SCRIPT_TIMEOUT as i64..=MAX_SCRIPT_TIMEOUT as i64)
                        .contains(&seconds) =>
                {
                    config.scripts.timeout_seconds = seconds as u64
                }
                Some(_) => warn(
                    warnings,
                    &path,
                    &format!(
                        "must be between {MIN_SCRIPT_TIMEOUT} and {MAX_SCRIPT_TIMEOUT}; ignored"
                    ),
                ),
                None => warn(warnings, &path, "must be an integer; ignored"),
            },
            other => warn(
                warnings,
                &path,
                &format!("unknown key {other:?}; kept but ignored"),
            ),
        }
    }
}

fn apply_ui(config: &mut Config, section: &toml::Table, prefix: &str, warnings: &mut Vec<Warning>) {
    for (key, value) in section {
        let path = format!("{prefix}.{key}");
        match key.as_str() {
            "sidebar_width" => match value
                .as_float()
                .or_else(|| value.as_integer().map(|n| n as f64))
            {
                Some(width) if (MIN_SIDEBAR_WIDTH..=MAX_SIDEBAR_WIDTH).contains(&width) => {
                    config.ui.sidebar_width = width
                }
                Some(_) => warn(
                    warnings,
                    &path,
                    &format!(
                        "must be between {MIN_SIDEBAR_WIDTH} and {MAX_SIDEBAR_WIDTH}; ignored"
                    ),
                ),
                None => warn(warnings, &path, "must be a number; ignored"),
            },
            "show_versions" => match value.as_bool() {
                Some(on) => config.ui.show_versions = on,
                None => warn(warnings, &path, "must be a boolean; ignored"),
            },
            other => warn(
                warnings,
                &path,
                &format!("unknown key {other:?}; kept but ignored"),
            ),
        }
    }
}

fn apply_override(
    config: &mut Config,
    key: &str,
    raw: &str,
    origin: &str,
    warnings: &mut Vec<Warning>,
) {
    let parsed = match key {
        "extensions.show_system" => raw.parse::<bool>().ok().map(TomlValue::Boolean),
        "extensions.hidden" => {
            let ids: Vec<TomlValue> = raw
                .split(',')
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(|id| TomlValue::String(id.to_owned()))
                .collect();
            Some(TomlValue::Array(ids))
        }
        "actions.timeout_seconds" => raw.parse::<i64>().ok().map(TomlValue::Integer),
        "scripts.timeout_seconds" => raw.parse::<i64>().ok().map(TomlValue::Integer),
        "ui.sidebar_width" => raw.parse::<f64>().ok().map(TomlValue::Float),
        "ui.show_versions" => raw.parse::<bool>().ok().map(TomlValue::Boolean),
        _ => {
            warn(
                warnings,
                key,
                &format!("unknown setting from {origin}; ignored"),
            );
            return;
        }
    };
    let Some(value) = parsed else {
        warn(
            warnings,
            key,
            &format!("{raw:?} from {origin} is not valid for this setting; ignored"),
        );
        return;
    };
    let mut table = toml::Table::new();
    let mut value = value;
    let mut parts: Vec<&str> = key.split('.').collect();
    if let Some(last) = parts.pop()
        && let Some(section) = parts.first().copied()
    {
        let mut inner = toml::Table::new();
        inner.insert(last.to_owned(), value);
        table.insert(section.to_owned(), TomlValue::Table(inner));
        value = TomlValue::Table(table);
    }
    if let TomlValue::Table(table) = value {
        let mut scratch = Vec::new();
        apply_table(config, &table, "", &mut scratch);
        for warning in scratch {
            let mut warning = warning;
            warning.message = format!("{} (from {origin})", warning.message);
            warnings.push(warning);
        }
    }
}

fn warn(warnings: &mut Vec<Warning>, path: &str, message: &str) {
    warnings.push(Warning {
        path: path.to_owned(),
        message: message.to_owned(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_complete() {
        let loaded = load(&[], None, |_| None, &[]);
        assert_eq!(loaded.config, Config::default());
        assert!(loaded.warnings.is_empty());
        assert_eq!(loaded.source, Source::Defaults);
    }

    #[test]
    fn layers_merge_with_priority() {
        let dir = tempfile::tempdir().unwrap();
        let system = dir.path().join("system.toml");
        let user = dir.path().join("user.toml");
        std::fs::write(
            &system,
            "schema_version = 1\n[extensions]\nshow_system = false\n[actions]\ntimeout_seconds = 10\n",
        )
        .unwrap();
        std::fs::write(
            &user,
            "schema_version = 1\n[actions]\ntimeout_seconds = 20\n[ui]\nsidebar_width = 300\n",
        )
        .unwrap();
        let loaded = load(
            &[system],
            Some(&user),
            |name| (name == "DENIAL_PANEL_ACTIONS_TIMEOUT_SECONDS").then(|| "40".to_owned()),
            &[("ui.show_versions".to_owned(), "false".to_owned())],
        );
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        assert!(!loaded.config.extensions.show_system);
        assert_eq!(loaded.config.actions.timeout_seconds, 40);
        assert_eq!(loaded.config.scripts.timeout_seconds, 5);
        assert_eq!(loaded.config.ui.sidebar_width, 300.0);
        assert!(!loaded.config.ui.show_versions);
    }

    #[test]
    fn invalid_values_fall_back_with_warnings() {
        let mut config = Config::default();
        let mut warnings = Vec::new();
        apply_text(
            &mut config,
            "schema_version = 1\n[actions]\ntimeout_seconds = 0\n[scripts]\ntimeout_seconds = 999\n[ui]\nsidebar_width = 10\n[extensions]\nhidden = [\"../bad\"]\n",
            &mut warnings,
        )
        .unwrap();
        assert_eq!(config.actions.timeout_seconds, 30);
        assert_eq!(config.scripts.timeout_seconds, 5);
        assert_eq!(config.ui.sidebar_width, 320.0);
        assert!(config.extensions.hidden.is_empty());
        assert_eq!(warnings.len(), 4);
    }

    #[test]
    fn rejects_missing_or_wrong_version() {
        let mut config = Config::default();
        let mut warnings = Vec::new();
        assert!(apply_text(&mut config, "schema_version = 2\n", &mut warnings).is_err());
        assert!(apply_text(&mut config, "[ui]\nshow_versions = false\n", &mut warnings).is_err());
    }

    #[test]
    fn unknown_keys_are_kept_and_reported() {
        let mut config = Config::default();
        let mut warnings = Vec::new();
        apply_text(
            &mut config,
            "schema_version = 1\nfuture = \"yes\"\n[extensions]\nnew_key = 1\n",
            &mut warnings,
        )
        .unwrap();
        assert!(config.unknown.contains_key("future"));
        assert_eq!(warnings.len(), 2);
    }
}
