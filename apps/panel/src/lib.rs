//! Denial Panel: a settings-style shell whose pages come from installed
//! extension packages. By itself it has no pages.

pub mod app;
pub mod config;
pub mod features;
pub mod platform;
pub mod ui;
pub mod words;

/// Command-line options, parsed without touching the GUI.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cli {
    /// Dotted `key=value` configuration overrides.
    pub set: Vec<(String, String)>,
    /// Open on a page (`<extension-id>/<page-id>`).
    pub page: Option<String>,
    pub help: bool,
    pub version: bool,
}

pub const HELP: &str = "\
denial-panel — an extensible settings-style panel

USAGE:
    denial-panel [OPTIONS]

Extension packages are installed and removed with the system package manager
(pacman / apt), not by the panel.

OPTIONS:
    --set <KEY=VALUE>      Override a configuration value for this run
                           (extensions.show_system, extensions.hidden,
                           actions.timeout_seconds, scripts.timeout_seconds,
                           ui.sidebar_width, ui.show_versions)
    --page <EXT/PAGE>      Open on a given extension page
    -h, --help             Print this help
    -V, --version          Print the version
";

impl Cli {
    /// Parses arguments after the program name. Invalid input is reported
    /// as a message the caller prints before exiting with a usage error.
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut cli = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "-h" | "--help" => cli.help = true,
                "-V" | "--version" => cli.version = true,
                "--set" => {
                    let value = args
                        .next()
                        .ok_or_else(|| "--set needs KEY=VALUE".to_owned())?;
                    let (key, value) = value
                        .split_once('=')
                        .ok_or_else(|| format!("--set {value:?} is not KEY=VALUE"))?;
                    if key.is_empty() {
                        return Err(format!("--set {value:?} has an empty key"));
                    }
                    cli.set.push((key.to_owned(), value.to_owned()));
                }
                "--page" => {
                    let value = args
                        .next()
                        .ok_or_else(|| "--page needs <extension-id>/<page-id>".to_owned())?;
                    cli.page = Some(value);
                }
                other if other.starts_with("--set=") => {
                    let value = &other["--set=".len()..];
                    let (key, value) = value
                        .split_once('=')
                        .ok_or_else(|| format!("--set {value:?} is not KEY=VALUE"))?;
                    if key.is_empty() {
                        return Err(format!("--set {value:?} has an empty key"));
                    }
                    cli.set.push((key.to_owned(), value.to_owned()));
                }
                other if other.starts_with("--page=") => {
                    cli.page = Some(other["--page=".len()..].to_owned());
                }
                other => return Err(format!("unknown argument {other:?} (try --help)")),
            }
        }
        Ok(cli)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_set_and_page() {
        let cli = Cli::parse([
            "--set".to_owned(),
            "ui.show_versions=false".to_owned(),
            "--set=actions.timeout_seconds=12".to_owned(),
            "--page".to_owned(),
            "org.example.a/main".to_owned(),
        ])
        .unwrap();
        assert_eq!(cli.set.len(), 2);
        assert_eq!(cli.page.as_deref(), Some("org.example.a/main"));
    }

    #[test]
    fn rejects_bad_arguments() {
        assert!(Cli::parse(["--nope".to_owned()]).is_err());
        assert!(Cli::parse(["--set".to_owned()]).is_err());
        assert!(Cli::parse(["--set".to_owned(), "noequals".to_owned()]).is_err());
        assert!(Cli::parse(["--install".to_owned(), "a.deb".to_owned()]).is_err());
        assert!(Cli::parse(["--remove".to_owned(), "org.example.a".to_owned()]).is_err());
    }

    #[test]
    fn example_extension_and_schemas_are_valid() {
        let example = include_bytes!("../examples/hello/extension.json");
        let manifest = platform::manifest::parse_manifest(example).unwrap();
        assert_eq!(manifest.id, "org.example.hello");
        assert!(manifest.find_page("main").is_some());

        let eq_presets = include_bytes!("../examples/eq-presets/extension.json");
        let manifest = platform::manifest::parse_manifest(eq_presets).unwrap();
        assert_eq!(manifest.id, "org.example.eq-presets");
        assert!(manifest.dynamic);
        assert!(manifest.script.is_some());

        let scripted_js = include_bytes!("../examples/scripted-js/extension.json");
        let manifest = platform::manifest::parse_manifest(scripted_js).unwrap();
        assert_eq!(manifest.id, "org.example.scripted-js");
        assert!(manifest.dynamic);
        assert_eq!(
            manifest.script,
            Some(platform::manifest::ScriptProvider {
                entry: "main.js".to_owned()
            })
        );

        let config_schema: serde_json::Value =
            serde_json::from_str(include_str!("../config.schema.json")).unwrap();
        assert_eq!(config_schema["properties"]["schema_version"]["const"], 1);
        let extension_schema: serde_json::Value =
            serde_json::from_str(include_str!("../extension.schema.json")).unwrap();
        assert_eq!(extension_schema["required"][0], "schema_version");
        assert_eq!(extension_schema["properties"]["script"]["type"], "object");
        assert_eq!(
            extension_schema["properties"]["script"]["properties"]["engine"]["const"],
            "quickjs"
        );
    }
}
