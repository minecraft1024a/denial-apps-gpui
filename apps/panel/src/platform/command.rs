//! Actions declared by extensions: expanding their placeholders and running
//! the program directly, without a shell.

use std::path::Path;
use std::process::{Command as Process, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::extensions::Extension;
use super::manifest::{Command, Widget};
use super::values::Values;

/// Expands `{id}`, `{extension}`, `{extension_dir}` and
/// `{value:<item-id>}` in every argument. The program path itself is never
/// expanded. Unknown or malformed placeholders are errors, so a typo cannot
/// silently pass a literal brace string to the program.
pub fn expand_command(
    command: &Command,
    extension: &Extension,
    values: &Values,
    item_id: &str,
) -> Result<(std::path::PathBuf, Vec<String>), String> {
    let mut args = Vec::with_capacity(command.args.len());
    for arg in &command.args {
        args.push(expand_arg(arg, extension, values, item_id)?);
    }
    Ok((command.program.clone(), args))
}

fn expand_arg(
    arg: &str,
    extension: &Extension,
    values: &Values,
    item_id: &str,
) -> Result<String, String> {
    let mut expanded = String::with_capacity(arg.len());
    let mut rest = arg;
    while let Some(open) = rest.find('{') {
        let before = &rest[..open];
        if before.contains('}') {
            return Err(format!("unmatched '}}' in argument {arg:?}"));
        }
        expanded.push_str(before);
        let after = &rest[open + 1..];
        let close = after
            .find('}')
            .ok_or_else(|| format!("unclosed '{{' in argument {arg:?}"))?;
        let key = &after[..close];
        if key.contains('{') {
            return Err(format!("nested '{{' in argument {arg:?}"));
        }
        let value = match key {
            "id" => item_id.to_owned(),
            "extension" => extension.manifest.id.clone(),
            "extension_dir" => extension.root.to_string_lossy().into_owned(),
            key => match key.strip_prefix("value:") {
                Some(target) if !target.is_empty() => value_of(extension, values, target)?,
                _ => {
                    return Err(format!(
                        "unknown placeholder {{{key}}} in argument {arg:?} (expected {{id}}, {{extension}}, {{extension_dir}} or {{value:<item-id>}})"
                    ));
                }
            },
        };
        expanded.push_str(&value);
        rest = &after[close + 1..];
    }
    if rest.contains('}') {
        return Err(format!("unmatched '}}' in argument {arg:?}"));
    }
    expanded.push_str(rest);
    Ok(expanded)
}

/// Expands `{extension}` and `{extension_dir}` in a script provider's
/// arguments. Scripts receive all values as JSON on stdin, so value and item
/// placeholders are rejected here.
pub fn expand_script_command(
    command: &Command,
    extension: &Extension,
) -> Result<(std::path::PathBuf, Vec<String>), String> {
    let mut args = Vec::with_capacity(command.args.len());
    for arg in &command.args {
        args.push(expand_script_arg(arg, extension)?);
    }
    Ok((command.program.clone(), args))
}

fn expand_script_arg(arg: &str, extension: &Extension) -> Result<String, String> {
    let mut expanded = String::with_capacity(arg.len());
    let mut rest = arg;
    while let Some(open) = rest.find('{') {
        let before = &rest[..open];
        if before.contains('}') {
            return Err(format!("unmatched '}}' in argument {arg:?}"));
        }
        expanded.push_str(before);
        let after = &rest[open + 1..];
        let close = after
            .find('}')
            .ok_or_else(|| format!("unclosed '{{' in argument {arg:?}"))?;
        let key = &after[..close];
        if key.contains('{') {
            return Err(format!("nested '{{' in argument {arg:?}"));
        }
        let value = match key {
            "extension" => extension.manifest.id.clone(),
            "extension_dir" => extension.root.to_string_lossy().into_owned(),
            _ => {
                return Err(format!(
                    "unknown placeholder {{{key}}} in script argument {arg:?} (expected {{extension}} or {{extension_dir}})"
                ));
            }
        };
        expanded.push_str(&value);
        rest = &after[close + 1..];
    }
    if rest.contains('}') {
        return Err(format!("unmatched '}}' in argument {arg:?}"));
    }
    expanded.push_str(rest);
    Ok(expanded)
}

fn value_of(extension: &Extension, values: &Values, target: &str) -> Result<String, String> {
    let item = extension
        .manifest
        .find_item(target)
        .ok_or_else(|| format!("{{value:{target}}} names an item this extension does not have"))?;
    match &item.widget {
        Widget::Info { value } => Ok(value.resolve(crate::words::language()).to_owned()),
        Widget::Action { .. } => Err(format!(
            "{{value:{target}}} names an action, which has no value"
        )),
        Widget::Toggle { .. } | Widget::Choice { .. } | Widget::Slider { .. } => {
            let value = values
                .get(&extension.manifest.id, item)
                .ok_or_else(|| format!("{{value:{target}}} has no value"))?;
            Ok(match value {
                Value::String(text) => text,
                Value::Bool(on) => on.to_string(),
                Value::Number(number) => number.to_string(),
                other => other.to_string(),
            })
        }
    }
}

/// Runs `program` with `args` directly (no shell), with stdin, stdout and
/// stderr closed off, killing it after `timeout`. The result is `Ok` only on
/// a zero exit status.
pub fn execute(program: &Path, args: &[String], timeout: Duration) -> Result<(), String> {
    let mut child = Process::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("could not start {}: {error}", program.display()))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    Ok(())
                } else {
                    Err(format!("{} exited with {status}", program.display()))
                };
            }
            Ok(None) => {
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "{} timed out after {} seconds",
                        program.display(),
                        timeout.as_secs()
                    ));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("could not wait for {}: {error}", program.display()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::manifest::parse_manifest;
    use std::path::PathBuf;

    fn extension() -> Extension {
        let value = serde_json::json!({
            "schema_version": 1,
            "id": "org.example.cmd",
            "name": "Cmd",
            "pages": [{
                "id": "main",
                "title": "Main",
                "sections": [{
                    "items": [
                        { "id": "on", "type": "toggle", "title": "On", "default": true },
                        { "id": "level", "type": "slider", "title": "Level", "min": 0, "max": 10, "default": 3 },
                        { "id": "note", "type": "info", "title": "Note", "value": "hello" },
                        { "id": "go", "type": "action", "title": "Go",
                          "command": { "program": "/bin/echo", "args": ["{extension}", "{id}", "{value:on}", "{value:level}", "{value:note}", "{extension_dir}"] } }
                    ]
                }]
            }]
        });
        Extension {
            manifest: parse_manifest(&serde_json::to_vec(&value).unwrap()).unwrap(),
            root: PathBuf::from("/tmp/ext"),
            source: super::super::extensions::Source::User,
        }
    }

    #[test]
    fn expands_known_placeholders() {
        let extension = extension();
        let values = Values::default();
        let item = extension.manifest.find_item("go").unwrap();
        let Widget::Action {
            command: Some(command),
            ..
        } = &item.widget
        else {
            panic!();
        };
        let (program, args) = expand_command(command, &extension, &values, "go").unwrap();
        assert_eq!(program, PathBuf::from("/bin/echo"));
        assert_eq!(
            args,
            vec!["org.example.cmd", "go", "true", "3.0", "hello", "/tmp/ext"]
        );
    }

    #[test]
    fn expands_script_placeholders_only() {
        let extension = extension();
        let command = Command {
            program: PathBuf::from("/usr/bin/python3"),
            args: vec![
                "{extension_dir}/main.py".to_owned(),
                "{extension}".to_owned(),
            ],
        };
        let (program, args) = expand_script_command(&command, &extension).unwrap();
        assert_eq!(program, PathBuf::from("/usr/bin/python3"));
        assert_eq!(args, vec!["/tmp/ext/main.py", "org.example.cmd"]);
        let bad = Command {
            program: PathBuf::from("/bin/true"),
            args: vec!["{value:on}".to_owned()],
        };
        assert!(expand_script_command(&bad, &extension).is_err());
    }

    #[test]
    fn rejects_unknown_or_malformed_placeholders() {
        let extension = extension();
        let values = Values::default();
        let command = |arg: &str| Command {
            program: PathBuf::from("/bin/true"),
            args: vec![arg.to_owned()],
        };
        assert!(expand_command(&command("{nope}"), &extension, &values, "go").is_err());
        assert!(expand_command(&command("{value:missing}"), &extension, &values, "go").is_err());
        assert!(expand_command(&command("{value:go}"), &extension, &values, "go").is_err());
        assert!(expand_command(&command("{unclosed"), &extension, &values, "go").is_err());
        assert!(expand_command(&command("}"), &extension, &values, "go").is_err());
    }

    #[test]
    fn executes_and_times_out() {
        assert!(execute(Path::new("/bin/true"), &[], Duration::from_secs(2)).is_ok());
        assert!(execute(Path::new("/bin/false"), &[], Duration::from_secs(2)).is_err());
        assert!(
            execute(
                Path::new("/bin/sh"),
                &["-c".to_owned(), "sleep 5".to_owned()],
                Duration::from_millis(50)
            )
            .unwrap_err()
            .contains("timed out")
        );
    }
}
