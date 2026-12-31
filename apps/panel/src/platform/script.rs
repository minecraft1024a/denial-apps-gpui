//! Script providers: extension logic written in an interpreted language
//! (Python, JavaScript, shell, …).
//!
//! The panel never embeds an interpreter or loads code into its own process.
//! It runs the extension's declared interpreter with an argument vector (no
//! shell), or the separate `denial-panel-js` helper for JavaScript, writes one
//! JSON request to stdin, closes stdin, reads one bounded JSON response from
//! stdout and kills the whole process group on timeout. See
//! `docs/decisions/0010-extensible-panel.md` and
//! `docs/decisions/0011-panel-quickjs-helper.md` for the protocol and its
//! security limits.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command as Process, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use super::command::expand_script_command;
use super::extensions::Extension;
use super::manifest::{Page, ScriptProvider, parse_pages};

pub const SCRIPT_PROTOCOL: u32 = 1;
pub const MAX_SCRIPT_OUTPUT_BYTES: usize = 1024 * 1024;
pub const MAX_SCRIPT_ERROR_BYTES: usize = 16 * 1024;
pub const MAX_SCRIPT_SOURCE_BYTES: usize = 512 * 1024;
pub const MAX_ACTION_MESSAGE_BYTES: usize = 500;
const MAX_VALUE_UPDATES: usize = 512;
const IO_GRACE: Duration = Duration::from_secs(1);
/// Extra time the panel waits before killing the QuickJS helper. The helper
/// enforces the configured timeout itself and needs a moment to kill any
/// child process it started and write its error response.
const JS_HELPER_BACKSTOP_GRACE: Duration = Duration::from_millis(500);
const JS_HELPER_NAME: &str = "denial-panel-js";

#[derive(Serialize)]
struct Request<'a> {
    protocol: u32,
    op: &'a str,
    extension: &'a str,
    extension_dir: String,
    /// The panel's current language tag, for extensions that localize their
    /// own dynamic text.
    language: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    handler: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    item: Option<&'a str>,
    values: BTreeMap<String, Value>,
    /// JavaScript source for the QuickJS helper; never sent to process
    /// providers.
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<&'a str>,
    /// The script timeout in milliseconds, used by the QuickJS helper for its
    /// interrupt handler and host calls. Process providers ignore it.
    #[serde(skip_serializing_if = "Option::is_none")]
    timeout_ms: Option<u64>,
}

/// What an action handler returned: an optional message for the status chip
/// and optional validated updates to widget values.
#[derive(Clone, Debug, PartialEq)]
pub struct ActionResult {
    pub message: Option<String>,
    pub values: BTreeMap<String, Value>,
}

/// Runs the extension's script with `op: "describe"` and parses the pages it
/// returns. `values` holds the panel's current values (stored values and,
/// once pages are known, their defaults).
pub fn describe(
    extension: &Extension,
    values: BTreeMap<String, Value>,
    language: &str,
    timeout: Duration,
) -> Result<Vec<Page>, String> {
    let output = call_provider(extension, "describe", None, None, values, language, timeout)?;
    let object = parse_response_object(&output)?;
    if let Some(error) = response_error(&object) {
        return Err(error);
    }
    let pages = object
        .get("pages")
        .ok_or_else(|| "describe response has no \"pages\" array".to_owned())?;
    parse_pages(pages).map_err(|error| format!("describe response pages: {error}"))
}

/// Runs the extension's script with `op: "action"` for `handler`. Returned
/// values are checked against the current manifest items; unknown items or
/// values that do not fit their widget are errors.
pub fn action(
    extension: &Extension,
    handler: &str,
    item: &str,
    values: BTreeMap<String, Value>,
    language: &str,
    timeout: Duration,
) -> Result<ActionResult, String> {
    let output = call_provider(
        extension,
        "action",
        Some(handler),
        Some(item),
        values,
        language,
        timeout,
    )?;
    let object = parse_response_object(&output)?;
    if let Some(error) = response_error(&object) {
        return Err(error);
    }
    let message = match object.get("message") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => {
            let text = text.trim();
            if text.is_empty() {
                None
            } else if text.len() > MAX_ACTION_MESSAGE_BYTES {
                return Err(format!(
                    "action message is longer than {MAX_ACTION_MESSAGE_BYTES} bytes"
                ));
            } else if text.chars().any(char::is_control) {
                return Err("action message contains control characters".to_owned());
            } else {
                Some(text.to_owned())
            }
        }
        Some(_) => return Err("action message must be a string".to_owned()),
    };
    let mut updates = BTreeMap::new();
    if let Some(value) = object.get("values").filter(|value| !value.is_null()) {
        let map = value
            .as_object()
            .ok_or_else(|| "action values must be an object".to_owned())?;
        if map.len() > MAX_VALUE_UPDATES {
            return Err(format!(
                "action tried to update more than {MAX_VALUE_UPDATES} values"
            ));
        }
        for (id, raw) in map {
            let item = extension
                .manifest
                .find_item(id)
                .ok_or_else(|| format!("action tried to set unknown item {id:?}"))?;
            let coerced = item
                .coerce_value(raw)
                .ok_or_else(|| format!("action returned a value that does not fit item {id:?}"))?;
            updates.insert(id.clone(), coerced);
        }
    }
    Ok(ActionResult {
        message,
        values: updates,
    })
}

fn call_provider(
    extension: &Extension,
    op: &str,
    handler: Option<&str>,
    item: Option<&str>,
    values: BTreeMap<String, Value>,
    language: &str,
    timeout: Duration,
) -> Result<Vec<u8>, String> {
    let script = extension
        .manifest
        .script
        .as_ref()
        .ok_or_else(|| format!("{} has no script provider", extension.manifest.id))?;
    let extension_dir = extension.root.to_string_lossy().into_owned();
    match script {
        ScriptProvider::Process(command) => {
            let (program, args) = expand_script_command(command, extension)?;
            let request = Request {
                protocol: SCRIPT_PROTOCOL,
                op,
                extension: &extension.manifest.id,
                extension_dir,
                language,
                handler,
                item,
                values,
                source: None,
                timeout_ms: None,
            };
            run_script(&program, &args, &request, timeout)
        }
        ScriptProvider::QuickJs { entry } => {
            let root = std::fs::canonicalize(&extension.root).map_err(|error| {
                format!(
                    "could not inspect extension directory {}: {error}",
                    extension.root.display()
                )
            })?;
            let source = read_script_source(&root, entry)?;
            let helper = js_helper_path()?;
            let timeout_ms = timeout.as_millis().clamp(1, u64::MAX as u128) as u64;
            let request = Request {
                protocol: SCRIPT_PROTOCOL,
                op,
                extension: &extension.manifest.id,
                extension_dir: root.to_string_lossy().into_owned(),
                language,
                handler,
                item,
                values,
                source: Some(&source),
                timeout_ms: Some(timeout_ms),
            };
            run_script(
                &helper,
                &[],
                &request,
                timeout.saturating_add(JS_HELPER_BACKSTOP_GRACE),
            )
        }
    }
}

fn read_script_source(root: &Path, entry: &str) -> Result<String, String> {
    let joined = root.join(entry);
    let path = std::fs::canonicalize(&joined)
        .map_err(|error| format!("could not inspect {}: {error}", joined.display()))?;
    if !path.starts_with(root) {
        return Err(format!(
            "script entry {entry:?} resolves outside the extension directory"
        ));
    }
    let metadata = std::fs::metadata(&path)
        .map_err(|error| format!("could not inspect {}: {error}", path.display()))?;
    if !metadata.is_file() {
        return Err(format!("{} is not a regular file", path.display()));
    }
    if metadata.len() > MAX_SCRIPT_SOURCE_BYTES as u64 {
        return Err(format!(
            "{} is larger than {MAX_SCRIPT_SOURCE_BYTES} bytes",
            path.display()
        ));
    }
    let file = std::fs::File::open(&path)
        .map_err(|error| format!("could not open {}: {error}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(MAX_SCRIPT_SOURCE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    if bytes.len() > MAX_SCRIPT_SOURCE_BYTES {
        return Err(format!(
            "{} is larger than {MAX_SCRIPT_SOURCE_BYTES} bytes",
            path.display()
        ));
    }
    String::from_utf8(bytes).map_err(|_| format!("{} is not valid UTF-8", path.display()))
}

/// Finds the bundled QuickJS helper process. `DENIAL_PANEL_JS_HELPER` may
/// name an explicit absolute path (used by tests and packagers); otherwise
/// the helper is looked for beside the panel binary, one directory up (for
/// `cargo test` binaries under `target/debug/deps`), and in the system
/// libexec directories used by distribution packages.
fn js_helper_path() -> Result<std::path::PathBuf, String> {
    if let Some(value) = std::env::var_os("DENIAL_PANEL_JS_HELPER") {
        let path = std::path::PathBuf::from(value);
        if path.is_absolute() && path.is_file() {
            return Ok(path);
        }
        return Err(format!(
            "DENIAL_PANEL_JS_HELPER does not name an absolute file: {}",
            path.display()
        ));
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join(JS_HELPER_NAME));
        if let Some(parent) = dir.parent() {
            candidates.push(parent.join(JS_HELPER_NAME));
        }
    }
    candidates.push(std::path::PathBuf::from("/usr/libexec/denial-panel").join(JS_HELPER_NAME));
    candidates.push(std::path::PathBuf::from("/usr/lib/denial-panel").join(JS_HELPER_NAME));
    candidates.push(std::path::PathBuf::from("/usr/bin").join(JS_HELPER_NAME));
    for candidate in &candidates {
        if candidate.is_file() {
            return Ok(candidate.clone());
        }
    }
    Err(format!(
        "JavaScript helper {JS_HELPER_NAME} not found; looked in {}",
        candidates
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

fn parse_response_object(bytes: &[u8]) -> Result<serde_json::Map<String, Value>, String> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| "script output is not valid UTF-8".to_owned())?
        .trim();
    let value: Value = serde_json::from_str(text)
        .map_err(|error| format!("script output is not valid JSON: {error}"))?;
    value
        .as_object()
        .cloned()
        .ok_or_else(|| "script response must be a JSON object".to_owned())
}

fn response_error(object: &serde_json::Map<String, Value>) -> Option<String> {
    if let Some(Value::String(error)) = object.get("error")
        && !error.trim().is_empty()
    {
        return Some(error.trim().to_owned());
    }
    if let Some(ok) = object.get("ok").and_then(Value::as_bool)
        && !ok
    {
        return Some(
            object
                .get("message")
                .and_then(Value::as_str)
                .filter(|message| !message.trim().is_empty())
                .map(|message| message.trim().to_owned())
                .unwrap_or_else(|| "script reported failure".to_owned()),
        );
    }
    None
}

fn read_bounded(mut reader: impl Read, limit: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let read = match reader.read(&mut buf) {
            Ok(0) => return Ok(out),
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(format!("could not read script output: {error}")),
        };
        if out.len() + read > limit {
            return Err(format!(
                "script wrote more than {} KiB to stdout",
                limit / 1024
            ));
        }
        out.extend_from_slice(&buf[..read]);
    }
}

fn read_capped(mut reader: impl Read, limit: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let read = match reader.read(&mut buf) {
            Ok(0) => return out,
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return out,
        };
        let room = limit.saturating_sub(out.len());
        if room > 0 {
            out.extend_from_slice(&buf[..read.min(room)]);
        }
    }
}

fn run_script(
    program: &Path,
    args: &[String],
    request: &Request<'_>,
    timeout: Duration,
) -> Result<Vec<u8>, String> {
    let payload = serde_json::to_vec(request)
        .map_err(|error| format!("could not encode script request: {error}"))?;
    let mut command = Process::new(program);
    command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    use std::os::unix::process::CommandExt;
    command.process_group(0);
    let mut child = command
        .spawn()
        .map_err(|error| format!("could not start {}: {error}", program.display()))?;
    let pid = child.id() as i32;
    let mut stdin = child.stdin.take();
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| format!("could not capture stdout of {}", program.display()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| format!("could not capture stderr of {}", program.display()))?;

    let (wait_tx, wait_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = wait_tx.send(child.wait());
    });
    std::thread::spawn(move || {
        if let Some(mut stdin) = stdin.take() {
            let _ = stdin.write_all(&payload);
            let _ = stdin.flush();
        }
    });
    let (out_tx, out_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = out_tx.send(read_bounded(stdout, MAX_SCRIPT_OUTPUT_BYTES));
    });
    let (err_tx, err_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = err_tx.send(read_capped(stderr, MAX_SCRIPT_ERROR_BYTES));
    });

    let kill = || {
        // SAFETY: kill only sends a signal to the process group this process
        // just created; a failure (already exited) is ignored.
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    };
    let status = match wait_rx.recv_timeout(timeout) {
        Ok(Ok(status)) => status,
        Ok(Err(error)) => {
            kill();
            return Err(format!("could not wait for {}: {error}", program.display()));
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            kill();
            let _ = wait_rx.recv_timeout(IO_GRACE);
            return Err(format!(
                "{} timed out after {} seconds",
                program.display(),
                timeout.as_secs()
            ));
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            return Err(format!("lost script process {}", program.display()));
        }
    };
    let output = match out_rx.recv_timeout(IO_GRACE) {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(error)) => {
            kill();
            return Err(error);
        }
        Err(_) => {
            kill();
            return Err(format!(
                "{} did not close stdout after exiting",
                program.display()
            ));
        }
    };
    let stderr_text = err_rx
        .recv_timeout(IO_GRACE)
        .map(|bytes| String::from_utf8_lossy(&bytes).trim().to_owned())
        .unwrap_or_default();
    let suffix = if stderr_text.is_empty() {
        String::new()
    } else {
        format!(" (stderr: {stderr_text})")
    };
    if !status.success() {
        if let Ok(object) = parse_response_object(&output)
            && let Some(error) = response_error(&object)
        {
            return Err(error);
        }
        return Err(format!(
            "{} exited with {status}{suffix}",
            program.display()
        ));
    }
    if output.is_empty() {
        return Err(format!(
            "{} produced no JSON response{suffix}",
            program.display()
        ));
    }
    match parse_response_object(&output) {
        Ok(object) => {
            if let Some(error) = response_error(&object) {
                return Err(format!("{error}{suffix}"));
            }
            Ok(output)
        }
        Err(error) => Err(format!("{error}{suffix}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::extensions::Source;
    use crate::platform::manifest::parse_manifest;
    use std::path::PathBuf;

    fn shell_extension(dir: &Path, script: &str, dynamic: bool, with_pages: bool) -> Extension {
        std::fs::write(dir.join("run.sh"), script).unwrap();
        let mut manifest = serde_json::json!({
            "schema_version": 1,
            "id": "org.example.script",
            "name": "Script",
            "script": { "program": "/bin/sh", "args": ["{extension_dir}/run.sh"] }
        });
        if dynamic {
            manifest["dynamic"] = Value::from(true);
        }
        if with_pages {
            manifest["pages"] = serde_json::json!([{
                "id": "main",
                "title": "Main",
                "sections": [{ "items": [
                    { "id": "n", "type": "slider", "title": "N", "min": 0, "max": 10, "default": 2 },
                    { "id": "go", "type": "action", "title": "Go", "handler": "bump" }
                ] }]
            }]);
        }
        let manifest = parse_manifest(&serde_json::to_vec(&manifest).unwrap()).unwrap();
        Extension {
            manifest,
            root: dir.to_path_buf(),
            source: Source::User,
        }
    }

    #[test]
    fn describe_parses_pages_from_a_script() {
        let dir = tempfile::tempdir().unwrap();
        let script = r#"cat >/dev/null; printf '%s' '{"pages":[{"id":"main","title":"Main","sections":[{"items":[{"id":"n","type":"slider","title":"N","min":0,"max":10,"default":2},{"id":"go","type":"action","title":"Go","handler":"bump"}]}]}]}'"#;
        let extension = shell_extension(dir.path(), script, true, false);
        let pages = describe(&extension, BTreeMap::new(), "en", Duration::from_secs(2)).unwrap();
        assert_eq!(pages.len(), 1);
        assert!(matches!(
            pages[0].sections[0].items[1].widget,
            crate::platform::manifest::Widget::Action {
                handler: Some(_),
                ..
            }
        ));
    }

    #[test]
    fn script_receives_language_and_may_return_localized_pages() {
        let dir = tempfile::tempdir().unwrap();
        let script = r#"req=$(cat); if printf '%s' "$req" | grep -q '"language":"zh-Hans"'; then printf '%s' '{"pages":[{"id":"main","title":{"en":"Main","zh-Hans":"主页"},"sections":[{"items":[{"id":"x","type":"info","title":"X","value":"1"}]}]}]}'; else printf '%s' '{"error":"missing language"}'; fi"#;
        let extension = shell_extension(dir.path(), script, true, false);
        let pages = describe(
            &extension,
            BTreeMap::new(),
            "zh-Hans",
            Duration::from_secs(2),
        )
        .unwrap();
        assert_eq!(
            pages[0]
                .title
                .resolve(denial_look::words::Language::Chinese),
            "主页"
        );
    }

    #[test]
    fn action_returns_message_and_validated_values() {
        let dir = tempfile::tempdir().unwrap();
        let script =
            r#"cat >/dev/null; printf '%s' '{"ok":true,"message":"Bumped","values":{"n":5}}'"#;
        let extension = shell_extension(dir.path(), script, false, true);
        let result = action(
            &extension,
            "bump",
            "go",
            BTreeMap::new(),
            "en",
            Duration::from_secs(2),
        )
        .unwrap();
        assert_eq!(result.message.as_deref(), Some("Bumped"));
        assert_eq!(result.values.get("n"), Some(&Value::from(5.0)));

        let bad = r#"cat >/dev/null; printf '%s' '{"values":{"n":50}}'"#;
        let extension = shell_extension(dir.path(), bad, false, true);
        assert!(
            action(
                &extension,
                "bump",
                "go",
                BTreeMap::new(),
                "en",
                Duration::from_secs(2)
            )
            .is_err()
        );
    }

    #[test]
    fn reports_script_errors_and_timeouts() {
        let dir = tempfile::tempdir().unwrap();
        let script = r#"cat >/dev/null; printf '%s' '{"error":"nope"}'"#;
        let extension = shell_extension(dir.path(), script, true, false);
        assert_eq!(
            describe(&extension, BTreeMap::new(), "en", Duration::from_secs(2)).unwrap_err(),
            "nope"
        );

        let script = "cat >/dev/null; sleep 5";
        let extension = shell_extension(dir.path(), script, true, false);
        assert!(
            describe(
                &extension,
                BTreeMap::new(),
                "en",
                Duration::from_millis(100)
            )
            .unwrap_err()
            .contains("timed out")
        );
    }

    #[test]
    fn quickjs_source_must_stay_inside_the_extension_directory() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::write(
            root.join("main.js"),
            "panel.describe = () => ({ pages: [] });",
        )
        .unwrap();
        assert!(
            read_script_source(&root, "main.js")
                .unwrap()
                .contains("panel.describe")
        );

        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("outside.js"), "boom").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.path().join("outside.js"), root.join("escape.js"))
            .unwrap();
        let error = read_script_source(&root, "escape.js").unwrap_err();
        assert!(error.contains("outside"), "{error}");

        std::fs::write(
            root.join("huge.js"),
            vec![b'x'; MAX_SCRIPT_SOURCE_BYTES + 1],
        )
        .unwrap();
        let error = read_script_source(&root, "huge.js").unwrap_err();
        assert!(error.contains("larger"), "{error}");
    }

    #[test]
    fn example_scripted_extension_runs_with_python_when_available() {
        let python = Path::new("/usr/bin/python3");
        if !python.exists() {
            return;
        }
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/scripted");
        let manifest =
            crate::platform::extensions::read_manifest_file(&root.join("extension.json")).unwrap();
        let mut extension = Extension {
            manifest,
            root,
            source: Source::User,
        };
        let pages = describe(&extension, BTreeMap::new(), "en", Duration::from_secs(5)).unwrap();
        assert_eq!(pages.len(), 1);
        extension.manifest.pages = pages;
        let result = action(
            &extension,
            "bump",
            "bump",
            BTreeMap::new(),
            "en",
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(result.values.get("count"), Some(&Value::from(1.0)));
        assert!(result.message.is_some());
    }
}
