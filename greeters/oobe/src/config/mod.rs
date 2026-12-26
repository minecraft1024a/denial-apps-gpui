//! The wizard's system configuration, bound to `config.schema.json`.
//!
//! One file, under `$XDG_CONFIG_DIRS/denial-oobe/config.toml`, read once at
//! start. It is the administrator's: the wizard never writes it. Every leaf
//! has a default, so a file holding only `schema_version = 1` is complete.
//! A value that fails its constraint falls back to that default and is
//! reported; an unknown key is kept in [`Config::unknown`] and reported too,
//! never dropped, so the administrator sees the typo instead of a silently
//! ignored setting. A file that cannot be read at all (bad TOML, a schema
//! version this program does not know, the account step turned off) is
//! reported and the wizard starts with the defaults, so a bad file cannot
//! block first start.

use std::path::{Path, PathBuf};

/// The schema version this program reads. A file naming another is refused
/// whole, with its version in the error, rather than read halfway.
pub const SCHEMA_VERSION: u32 = 1;

/// The default file, as `schema_version = 1` alone would give.
pub const DEFAULT_FILE: &str = "schema_version = 1\n";

/// Which steps the wizard shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Steps {
    pub welcome: bool,
    pub language: bool,
    pub wifi: bool,
    pub updates: bool,
    /// The wizard cannot finish without an account; a configuration that
    /// turns this step off is refused, see [`Config`].
    pub account: bool,
}

impl Default for Steps {
    fn default() -> Self {
        Self {
            welcome: true,
            language: true,
            wifi: true,
            updates: true,
            account: true,
        }
    }
}

/// How the account step creates the first user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub shell: PathBuf,
    pub groups: Vec<String>,
}

impl Default for Account {
    fn default() -> Self {
        Self {
            shell: PathBuf::from("/bin/bash"),
            groups: ["wheel", "video", "input", "audio"]
                .map(String::from)
                .to_vec(),
        }
    }
}

/// Whether the wizard shows its built-in on-screen keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShowOsk {
    /// Show it unless the device has a physical keyboard.
    #[default]
    Auto,
    /// Always show it, even when a physical keyboard is present.
    Always,
    /// Never show it.
    Never,
}

impl ShowOsk {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(ShowOsk::Auto),
            "always" => Some(ShowOsk::Always),
            "never" => Some(ShowOsk::Never),
            _ => None,
        }
    }
}

/// How the on-screen keyboard behaves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keyboard {
    pub show_osk: ShowOsk,
}

/// What happens after the last step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finish {
    /// The session greetd starts for the new user. The wizard checks it is
    /// an absolute path before asking; see [`Finish::command`].
    pub command: PathBuf,
}

impl Default for Finish {
    fn default() -> Self {
        Self {
            command: PathBuf::from("/usr/bin/denial-session"),
        }
    }
}

impl Finish {
    /// The session as the argument greetd receives: the path alone, so the
    /// greeter never hands a shell a line to parse. `None` where the
    /// configured command is not an absolute path, which the wizard reports
    /// and treats as a missing session rather than running something else.
    pub fn command(&self) -> Option<&Path> {
        self.command.is_absolute().then_some(self.command.as_path())
    }
}

/// The configuration, as read.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub schema_version: u32,
    pub steps: Steps,
    pub account: Account,
    pub keyboard: Keyboard,
    pub finish: Finish,
    /// Keys this version does not know, kept with their dotted path so a
    /// later version can read them and the administrator can see the typo.
    pub unknown: toml::Table,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            steps: Steps::default(),
            account: Account::default(),
            keyboard: Keyboard::default(),
            finish: Finish::default(),
            unknown: toml::Table::new(),
        }
    }
}

/// What was wrong with a file that was still readable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    /// The key or value the warning is about, as the administrator wrote it.
    pub path: String,
    /// What was done about it.
    pub message: String,
}

/// A file that could not be used at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The file is not valid TOML.
    Syntax(String),
    /// The file is TOML but not this schema: a missing or wrong-typed
    /// `schema_version`, or a section that is not a table.
    Shape(String),
    /// `schema_version` names a version this program does not know.
    Version(u32),
    /// The file turns the account step off, which the wizard cannot do
    /// without: there would be no user to log in.
    NoAccount,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Syntax(error) => write!(f, "not valid TOML: {error}"),
            Error::Shape(error) => write!(f, "not this schema: {error}"),
            Error::Version(version) => {
                write!(f, "schema_version {version} is not one this program reads")
            }
            Error::NoAccount => write!(
                f,
                "steps.account = false would leave the device with no user; the account step is required"
            ),
        }
    }
}

impl std::error::Error for Error {}

/// Where a file was found, for the warning that says which one was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// The administrator's file, at this path.
    File(PathBuf),
    /// No file under `$XDG_CONFIG_DIRS`; the defaults.
    Defaults,
}

/// The configuration with what was wrong with it.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    pub config: Config,
    pub source: Source,
    /// Empty when the file was exactly right.
    pub warnings: Vec<Warning>,
}

/// The files to try, in order: `denial-oobe/config.toml` under each entry of
/// `$XDG_CONFIG_DIRS`, else `/etc`.
pub fn paths(config_dirs: Option<&std::ffi::OsStr>) -> Vec<PathBuf> {
    let roots: Vec<PathBuf> = config_dirs
        .filter(|value| !value.is_empty())
        .map(|value| std::env::split_paths(value).collect())
        .unwrap_or_else(|| vec![PathBuf::from("/etc")]);
    roots
        .into_iter()
        .map(|root| root.join("denial-oobe").join("config.toml"))
        .collect()
}

/// Reads the first file that exists; the defaults when none does. A file
/// that cannot be read or parsed is reported in `warnings` and the defaults
/// are used, so first start is never blocked by a bad system file.
pub fn load_from(candidates: &[PathBuf]) -> Loaded {
    for path in candidates {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let (config, warnings) = match parse(&text) {
                    Ok(parsed) => parsed,
                    Err(error) => (
                        Config::default(),
                        vec![Warning {
                            path: String::new(),
                            message: format!("{error}; using the defaults"),
                        }],
                    ),
                };
                return Loaded {
                    config,
                    source: Source::File(path.clone()),
                    warnings,
                };
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                // Unreadable is not the same as absent: say so, with the
                // defaults, rather than passing over the administrator's file
                // in silence.
                return Loaded {
                    config: Config::default(),
                    source: Source::File(path.clone()),
                    warnings: vec![Warning {
                        path: String::new(),
                        message: format!("could not read it ({error}); using the defaults"),
                    }],
                };
            }
        }
    }
    Loaded {
        config: Config::default(),
        source: Source::Defaults,
        warnings: Vec::new(),
    }
}

/// The configuration under `$XDG_CONFIG_DIRS`.
pub fn load() -> Loaded {
    load_from(&paths(std::env::var_os("XDG_CONFIG_DIRS").as_deref()))
}

/// Parses a file's text. A leaf that fails its constraint falls back to its
/// default with a warning; an unknown key is kept in [`Config::unknown`] with
/// a warning. Only a file that cannot be understood at all is an error.
pub fn parse(text: &str) -> Result<(Config, Vec<Warning>), Error> {
    let value: toml::Table =
        toml::from_str(text).map_err(|error| Error::Syntax(error.to_string()))?;
    let version = value
        .get("schema_version")
        .and_then(toml::Value::as_integer)
        .ok_or_else(|| Error::Shape("schema_version must be present and an integer".into()))?;
    let version = u32::try_from(version).map_err(|_| Error::Version(version.max(0) as u32))?;
    if version != SCHEMA_VERSION {
        return Err(Error::Version(version));
    }

    let mut config = Config::default();
    let mut warnings = Vec::new();
    let mut unknown = toml::Table::new();
    for (key, value) in &value {
        match key.as_str() {
            "schema_version" => {}
            "steps" => parse_steps(value, &mut config.steps, &mut warnings, &mut unknown),
            "account" => parse_account(value, &mut config.account, &mut warnings, &mut unknown),
            "keyboard" => parse_keyboard(value, &mut config.keyboard, &mut warnings, &mut unknown),
            "finish" => parse_finish(value, &mut config.finish, &mut warnings, &mut unknown),
            other => keep_unknown(&mut unknown, other, value, &mut warnings),
        }
    }
    if !config.steps.account {
        return Err(Error::NoAccount);
    }
    config.unknown = unknown;
    Ok((config, warnings))
}

fn parse_steps(
    value: &toml::Value,
    steps: &mut Steps,
    warnings: &mut Vec<Warning>,
    unknown: &mut toml::Table,
) {
    let Some(table) = section(value, "steps", warnings) else {
        return;
    };
    for (key, value) in table {
        match key.as_str() {
            "welcome" => bool_leaf(value, "steps.welcome", &mut steps.welcome, warnings),
            "language" => bool_leaf(value, "steps.language", &mut steps.language, warnings),
            "wifi" => bool_leaf(value, "steps.wifi", &mut steps.wifi, warnings),
            "updates" => bool_leaf(value, "steps.updates", &mut steps.updates, warnings),
            "account" => bool_leaf(value, "steps.account", &mut steps.account, warnings),
            other => keep_unknown(unknown, &format!("steps.{other}"), value, warnings),
        }
    }
}

fn parse_account(
    value: &toml::Value,
    account: &mut Account,
    warnings: &mut Vec<Warning>,
    unknown: &mut toml::Table,
) {
    let Some(table) = section(value, "account", warnings) else {
        return;
    };
    for (key, value) in table {
        match key.as_str() {
            "shell" => match value.as_str() {
                Some(shell) if !shell.is_empty() => account.shell = PathBuf::from(shell),
                _ => warnings.push(Warning {
                    path: "account.shell".into(),
                    message: "empty or not a path; using the default".into(),
                }),
            },
            "groups" => match value.as_array() {
                Some(list) => {
                    let mut groups = Vec::new();
                    for item in list {
                        match item.as_str() {
                            Some(group) if !group.is_empty() => groups.push(group.to_owned()),
                            _ => warnings.push(Warning {
                                path: "account.groups".into(),
                                message: format!(
                                    "{} is not a non-empty group name; it was left out",
                                    item
                                ),
                            }),
                        }
                    }
                    if groups.is_empty() && !list.is_empty() {
                        groups = Account::default().groups;
                        warnings.push(Warning {
                            path: "account.groups".into(),
                            message: "every group was invalid; using the defaults".into(),
                        });
                    }
                    account.groups = groups;
                }
                None => warnings.push(Warning {
                    path: "account.groups".into(),
                    message: "not a list of group names; using the defaults".into(),
                }),
            },
            other => keep_unknown(unknown, &format!("account.{other}"), value, warnings),
        }
    }
}

fn parse_keyboard(
    value: &toml::Value,
    keyboard: &mut Keyboard,
    warnings: &mut Vec<Warning>,
    unknown: &mut toml::Table,
) {
    let Some(table) = section(value, "keyboard", warnings) else {
        return;
    };
    for (key, value) in table {
        match key.as_str() {
            "show_osk" => match value.as_str().and_then(ShowOsk::parse) {
                Some(show_osk) => keyboard.show_osk = show_osk,
                None => warnings.push(Warning {
                    path: "keyboard.show_osk".into(),
                    message: "not auto, always or never; using the default".into(),
                }),
            },
            other => keep_unknown(unknown, &format!("keyboard.{other}"), value, warnings),
        }
    }
}

fn parse_finish(
    value: &toml::Value,
    finish: &mut Finish,
    warnings: &mut Vec<Warning>,
    unknown: &mut toml::Table,
) {
    let Some(table) = section(value, "finish", warnings) else {
        return;
    };
    for (key, value) in table {
        match key.as_str() {
            "command" => match value.as_str() {
                Some(command) if Path::new(command).is_absolute() => {
                    finish.command = PathBuf::from(command);
                }
                _ => warnings.push(Warning {
                    path: "finish.command".into(),
                    message: "not an absolute path; using the default".into(),
                }),
            },
            other => keep_unknown(unknown, &format!("finish.{other}"), value, warnings),
        }
    }
}

fn section<'a>(
    value: &'a toml::Value,
    path: &str,
    warnings: &mut Vec<Warning>,
) -> Option<&'a toml::Table> {
    match value.as_table() {
        Some(table) => Some(table),
        None => {
            warnings.push(Warning {
                path: path.to_owned(),
                message: "not a table; using the defaults".into(),
            });
            None
        }
    }
}

fn bool_leaf(value: &toml::Value, path: &str, target: &mut bool, warnings: &mut Vec<Warning>) {
    match value.as_bool() {
        Some(flag) => *target = flag,
        None => warnings.push(Warning {
            path: path.to_owned(),
            message: "not true or false; using the default".into(),
        }),
    }
}

fn keep_unknown(
    unknown: &mut toml::Table,
    path: &str,
    value: &toml::Value,
    warnings: &mut Vec<Warning>,
) {
    warnings.push(Warning {
        path: path.to_owned(),
        message: "unknown key; kept but ignored".into(),
    });
    unknown.insert(path.to_owned(), value.clone());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_ok(text: &str) -> (Config, Vec<Warning>) {
        parse(text).expect("parses")
    }

    #[test]
    fn defaults_when_empty() {
        let (config, warnings) = parse_ok(DEFAULT_FILE);
        assert_eq!(config, Config::default());
        assert!(warnings.is_empty());
    }

    #[test]
    fn every_step_can_be_turned_off_except_account() {
        let (config, _) = parse_ok(
            "schema_version = 1\n[steps]\nwelcome = false\nwifi = false\nupdates = false\nlanguage = false\n",
        );
        assert!(!config.steps.welcome);
        assert!(!config.steps.wifi);
        assert!(!config.steps.updates);
        assert!(!config.steps.language);
        assert!(config.steps.account);
    }

    #[test]
    fn account_step_is_required() {
        let error = parse("schema_version = 1\n[steps]\naccount = false\n").unwrap_err();
        assert_eq!(error, Error::NoAccount);
    }

    #[test]
    fn wrong_version_is_refused_whole() {
        let error = parse("schema_version = 2\n").unwrap_err();
        assert_eq!(error, Error::Version(2));
        let error = parse("").unwrap_err();
        assert!(matches!(error, Error::Shape(_)));
    }

    #[test]
    fn unknown_keys_are_kept_and_named() {
        let (config, warnings) = parse_ok(
            "schema_version = 1\nstpes = { wifi = false }\n[steps]\nwifi = true\nfrobnicate = 1\n",
        );
        assert!(config.unknown.contains_key("stpes"));
        assert!(config.unknown.contains_key("steps.frobnicate"));
        assert!(config.steps.wifi);
        let paths: Vec<_> = warnings.iter().map(|w| w.path.as_str()).collect();
        assert!(paths.contains(&"stpes"));
        assert!(paths.contains(&"steps.frobnicate"));
    }

    #[test]
    fn wrong_types_fall_back_per_field() {
        let (config, warnings) =
            parse_ok("schema_version = 1\n[steps]\nwifi = \"no\"\nupdates = false\n");
        assert!(config.steps.wifi);
        assert!(!config.steps.updates);
        assert!(warnings.iter().any(|w| w.path == "steps.wifi"));
        let (config, warnings) = parse_ok("schema_version = 1\nsteps = 3\n");
        assert_eq!(config.steps, Steps::default());
        assert!(warnings.iter().any(|w| w.path == "steps"));
    }

    #[test]
    fn bad_leaves_fall_back_with_a_warning() {
        let (config, warnings) = parse_ok(
            "schema_version = 1\n[account]\nshell = \"\"\ngroups = [\"wheel\", \"\", 7]\n[finish]\ncommand = \"denial-session\"\n",
        );
        assert_eq!(config.account.shell, Account::default().shell);
        assert_eq!(config.account.groups, vec!["wheel".to_string()]);
        assert_eq!(config.finish.command, Finish::default().command);
        let paths: Vec<_> = warnings.iter().map(|w| w.path.as_str()).collect();
        assert!(paths.contains(&"account.shell"));
        assert!(paths.contains(&"account.groups"));
        assert!(paths.contains(&"finish.command"));
    }

    #[test]
    fn all_invalid_groups_fall_back_to_defaults() {
        let (config, warnings) =
            parse_ok("schema_version = 1\n[account]\ngroups = [\"\", \"x\"]\n");
        // "x" is a valid name, so it is kept: only every entry invalid brings the defaults back.
        assert_eq!(config.account.groups, vec!["x".to_string()]);
        let (config, _) = parse_ok("schema_version = 1\n[account]\ngroups = [\"\", \"\"]\n");
        assert_eq!(config.account.groups, Account::default().groups);
        assert!(warnings.iter().any(|w| w.path == "account.groups"));
    }

    #[test]
    fn keyboard_show_osk_accepts_the_three_modes() {
        for (text, expected) in [
            ("auto", ShowOsk::Auto),
            ("always", ShowOsk::Always),
            ("never", ShowOsk::Never),
        ] {
            let (config, warnings) = parse_ok(&format!(
                "schema_version = 1\n[keyboard]\nshow_osk = \"{text}\"\n"
            ));
            assert_eq!(config.keyboard.show_osk, expected);
            assert!(warnings.is_empty());
        }
        let (config, warnings) =
            parse_ok("schema_version = 1\n[keyboard]\nshow_osk = \"sometimes\"\n");
        assert_eq!(config.keyboard.show_osk, ShowOsk::Auto);
        assert!(warnings.iter().any(|w| w.path == "keyboard.show_osk"));
    }

    #[test]
    fn finish_command_must_be_absolute() {
        let finish = Finish {
            command: PathBuf::from("denial-session"),
        };
        assert!(finish.command().is_none());
        assert_eq!(
            Finish::default().command(),
            Some(Path::new("/usr/bin/denial-session"))
        );
    }

    #[test]
    fn load_falls_through_missing_files_to_the_defaults() {
        let dir = std::env::temp_dir().join(format!("denial-oobe-test-{}", std::process::id()));
        let missing = dir.join("no-such-dir").join("config.toml");
        let loaded = load_from(std::slice::from_ref(&missing));
        assert_eq!(loaded.source, Source::Defaults);
        assert_eq!(loaded.config, Config::default());

        std::fs::create_dir_all(&dir).unwrap();
        let present = dir.join("config.toml");
        std::fs::write(&present, "schema_version = 1\n[steps]\nwifi = false\n").unwrap();
        let loaded = load_from(&[missing.clone(), present.clone()]);
        assert_eq!(loaded.source, Source::File(present.clone()));
        assert!(!loaded.config.steps.wifi);

        // A damaged file does not block first start: defaults with a warning.
        std::fs::write(&present, "schema_version = = 1\n").unwrap();
        let loaded = load_from(std::slice::from_ref(&present));
        assert_eq!(loaded.source, Source::File(present));
        assert_eq!(loaded.config, Config::default());
        assert_eq!(loaded.warnings.len(), 1);
        assert!(loaded.warnings[0].message.contains("defaults"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn config_dirs_split_like_the_spec() {
        let roots = paths(Some(std::ffi::OsStr::new("/a:/b")));
        assert_eq!(
            roots,
            vec![
                PathBuf::from("/a/denial-oobe/config.toml"),
                PathBuf::from("/b/denial-oobe/config.toml")
            ]
        );
        assert_eq!(
            paths(None),
            vec![PathBuf::from("/etc/denial-oobe/config.toml")]
        );
        assert_eq!(paths(Some(std::ffi::OsStr::new(""))), paths(None));
    }
}
