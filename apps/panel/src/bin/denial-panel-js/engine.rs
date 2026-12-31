//! QuickJS execution for the `denial-panel-js` helper.
//!
//! The script is evaluated in a fresh QuickJS runtime with a memory limit, a
//! stack limit and a deadline interrupt handler. The only host capabilities
//! exposed to JavaScript are the explicit functions documented in
//! `apps/panel/README.md`: `panel.log`, `panel.readText` (files inside the
//! extension directory only), `panel.run` (an absolute program, no shell) and
//! read-only `panel.extension`, `panel.extensionDir` and `panel.language`.
//! There is no Node.js API, no module loader and no implicit filesystem,
//! process or network access.

use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command as Process, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use rquickjs::{CatchResultExt, Context, Function, Runtime};
use serde::Deserialize;
use serde_json::{Value, json};

pub const MAX_REQUEST_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_SOURCE_BYTES: usize = 512 * 1024;
pub const MAX_MEMORY_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_STACK_BYTES: usize = 512 * 1024;
pub const MAX_READ_BYTES: usize = 256 * 1024;
pub const MAX_OUTPUT_BYTES: usize = 256 * 1024;
pub const MAX_LOG_BYTES: usize = 4096;
pub const MAX_ARGS: usize = 64;
pub const MAX_ARG_BYTES: usize = 4096;
pub const MAX_ERROR_BYTES: usize = 16 * 1024;
const DEFAULT_TIMEOUT_MS: u64 = 5000;
const MAX_TIMEOUT_MS: u64 = 120_000;
const IO_GRACE: Duration = Duration::from_secs(1);

#[derive(Deserialize)]
pub struct Request {
    pub protocol: u32,
    pub op: String,
    pub extension: String,
    pub extension_dir: String,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default)]
    pub handler: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

fn default_language() -> String {
    "en".to_owned()
}

const PRELUDE: &str = r#"(function () {
  "use strict";
  const hostLog = globalThis.__hostLog;
  const hostReadText = globalThis.__hostReadText;
  const hostRun = globalThis.__hostRun;
  const extension = String(globalThis.__panelExtension);
  const extensionDir = String(globalThis.__panelExtensionDir);
  const language = String(globalThis.__panelLanguage);
  delete globalThis.__hostLog;
  delete globalThis.__hostReadText;
  delete globalThis.__hostRun;
  delete globalThis.__panelExtension;
  delete globalThis.__panelExtensionDir;
  delete globalThis.__panelLanguage;

  function unwrap(raw) {
    const result = JSON.parse(raw);
    if (!result || result.ok !== true) {
      throw new Error(result && typeof result.error === "string" ? result.error : "host call failed");
    }
    return result.value;
  }

  function formatArg(value) {
    if (typeof value === "string") return value;
    try {
      const text = JSON.stringify(value);
      return text === undefined ? String(value) : text;
    } catch (_) {
      return String(value);
    }
  }

  const panel = {
    actions: Object.create(null),
    log(...args) {
      hostLog(args.map(formatArg).join(" "));
    },
    readText(path) {
      if (typeof path !== "string") {
        throw new TypeError("panel.readText path must be a string");
      }
      return unwrap(hostReadText(path));
    },
    run(program, args) {
      if (typeof program !== "string") {
        throw new TypeError("panel.run program must be a string");
      }
      if (args !== undefined && !Array.isArray(args)) {
        throw new TypeError("panel.run args must be an array");
      }
      const payload = JSON.stringify({
        program,
        args: (args || []).map(String),
      });
      return unwrap(hostRun(payload));
    },
  };
  Object.defineProperty(panel, "extension", {
    value: extension,
    writable: false,
    configurable: false,
    enumerable: true,
  });
  Object.defineProperty(panel, "extensionDir", {
    value: extensionDir,
    writable: false,
    configurable: false,
    enumerable: true,
  });
  Object.defineProperty(panel, "language", {
    value: language,
    writable: false,
    configurable: false,
    enumerable: true,
  });
  Object.defineProperty(globalThis, "panel", {
    value: panel,
    writable: true,
    configurable: true,
    enumerable: true,
  });
})();"#;

const DISPATCH: &str = r#"(function () {
  "use strict";
  const req = globalThis.__panelRequest;
  delete globalThis.__panelRequest;
  const panel = globalThis.panel;
  if (!panel) throw new Error("panel API is unavailable");
  const context = { item: req.item === undefined ? null : req.item };
  let result;
  if (req.op === "describe") {
    if (typeof panel.describe !== "function") {
      throw new Error("script must define panel.describe(values)");
    }
    result = panel.describe(req.values, context);
  } else if (req.op === "action") {
    const handlers = panel.actions;
    const fn = handlers && handlers[req.handler];
    if (typeof fn !== "function") {
      throw new Error(
        "script must define panel.actions[" + JSON.stringify(req.handler) + "](values)"
      );
    }
    result = fn(req.values, context);
  } else {
    throw new Error("unsupported op " + req.op);
  }
  if (result === undefined) throw new Error("handler returned undefined");
  const text = JSON.stringify(result);
  if (typeof text !== "string") {
    throw new Error("handler result is not JSON-serializable");
  }
  return text;
})()"#;

/// Executes one JSON request and returns one JSON response (either the
/// handler's JSON result or `{"error": "..."}`).
pub fn execute(request_json: &str) -> String {
    let request: Request = match serde_json::from_str(request_json) {
        Ok(request) => request,
        Err(error) => return error_response(&format!("invalid request JSON: {error}")),
    };
    if request.protocol != 1 {
        return error_response(&format!(
            "unsupported protocol {} (expected 1)",
            request.protocol
        ));
    }
    if request.op != "describe" && request.op != "action" {
        return error_response(&format!("unsupported op {:?}", request.op));
    }
    let Some(source) = request.source.as_deref() else {
        return error_response("request has no JavaScript source");
    };
    if source.len() > MAX_SOURCE_BYTES {
        return error_response(&format!(
            "JavaScript source is larger than {MAX_SOURCE_BYTES} bytes"
        ));
    }
    if request.op == "action" && request.handler.as_deref().is_none_or(str::is_empty) {
        return error_response("action request has no handler");
    }
    let timeout_ms = request
        .timeout_ms
        .unwrap_or(DEFAULT_TIMEOUT_MS)
        .clamp(1, MAX_TIMEOUT_MS);
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    match run_js(&request, request_json, source, deadline) {
        Ok(response) => response,
        Err(error) => error_response(&error),
    }
}

fn error_response(error: &str) -> String {
    json!({ "error": truncate_text(error, MAX_ERROR_BYTES) }).to_string()
}

fn truncate_text(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

fn run_js(
    request: &Request,
    request_json: &str,
    source: &str,
    deadline: Instant,
) -> Result<String, String> {
    let extension_root = canonical_extension_dir(&request.extension_dir)?;
    let runtime =
        Runtime::new().map_err(|error| format!("could not create QuickJS runtime: {error}"))?;
    runtime.set_memory_limit(MAX_MEMORY_BYTES);
    runtime.set_max_stack_size(MAX_STACK_BYTES);
    runtime.set_gc_threshold(4 * 1024 * 1024);
    runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() >= deadline)));

    let context = Context::full(&runtime)
        .map_err(|error| format!("could not create QuickJS context: {error}"))?;
    context.with(|ctx| {
        let globals = ctx.globals();

        let log_fn = Function::new(ctx.clone(), |text: String| {
            let text = truncate_text(&text, MAX_LOG_BYTES);
            let _ = writeln!(std::io::stderr(), "{text}");
        })
        .map_err(|error| format!("could not create host log function: {error}"))?;
        let read_root = extension_root.clone();
        let read_fn = Function::new(ctx.clone(), move |path: String| -> String {
            host_read_text(&read_root, &path)
        })
        .map_err(|error| format!("could not create host readText function: {error}"))?;
        let run_fn = Function::new(ctx.clone(), move |payload: String| -> String {
            host_run(&payload, deadline)
        })
        .map_err(|error| format!("could not create host run function: {error}"))?;

        globals
            .set("__hostLog", log_fn)
            .map_err(|error| format!("could not expose host log function: {error}"))?;
        globals
            .set("__hostReadText", read_fn)
            .map_err(|error| format!("could not expose host readText function: {error}"))?;
        globals
            .set("__hostRun", run_fn)
            .map_err(|error| format!("could not expose host run function: {error}"))?;
        globals
            .set("__panelExtension", request.extension.clone())
            .map_err(|error| format!("could not expose extension id: {error}"))?;
        globals
            .set(
                "__panelExtensionDir",
                extension_root.to_string_lossy().into_owned(),
            )
            .map_err(|error| format!("could not expose extension directory: {error}"))?;
        globals
            .set("__panelLanguage", request.language.clone())
            .map_err(|error| format!("could not expose language: {error}"))?;

        ctx.eval::<(), _>(PRELUDE)
            .catch(&ctx)
            .map_err(|error| format!("could not initialize panel API: {error}"))?;
        ctx.eval::<(), _>(source.to_owned())
            .catch(&ctx)
            .map_err(|error| format!("script error: {error}"))?;

        let request_value = ctx
            .json_parse(request_json.as_bytes().to_vec())
            .map_err(|error| format!("could not pass request to script: {error}"))?;
        globals
            .set("__panelRequest", request_value)
            .map_err(|error| format!("could not pass request to script: {error}"))?;
        let response: String = ctx
            .eval(DISPATCH)
            .catch(&ctx)
            .map_err(|error| format!("script error: {error}"))?;
        Ok(response)
    })
}

fn canonical_extension_dir(path: &str) -> Result<PathBuf, String> {
    validate_absolute_path(path, "extension_dir")?;
    let root = std::fs::canonicalize(path)
        .map_err(|error| format!("could not inspect extension_dir {path:?}: {error}"))?;
    if !root.is_dir() {
        return Err(format!("extension_dir {path:?} is not a directory"));
    }
    Ok(root)
}

fn validate_absolute_path(path: &str, what: &str) -> Result<(), String> {
    if path.is_empty() {
        return Err(format!("{what} must not be empty"));
    }
    if path.len() > MAX_ARG_BYTES {
        return Err(format!("{what} is longer than {MAX_ARG_BYTES} bytes"));
    }
    if path.contains('\0') {
        return Err(format!("{what} contains a NUL byte"));
    }
    let parsed = Path::new(path);
    if !parsed.is_absolute() {
        return Err(format!("{what} {path:?} must be an absolute path"));
    }
    Ok(())
}

fn host_read_text(root: &Path, path: &str) -> String {
    match read_extension_text(root, path) {
        Ok(text) => json!({ "ok": true, "value": text }).to_string(),
        Err(error) => json!({ "ok": false, "error": error }).to_string(),
    }
}

fn read_extension_text(root: &Path, relative: &str) -> Result<String, String> {
    if relative.is_empty() {
        return Err("path must not be empty".to_owned());
    }
    if relative.len() > MAX_ARG_BYTES {
        return Err(format!("path is longer than {MAX_ARG_BYTES} bytes"));
    }
    if relative.contains('\0') {
        return Err("path contains a NUL byte".to_owned());
    }
    let parsed = Path::new(relative);
    if parsed.is_absolute() {
        return Err(format!(
            "path {relative:?} must be relative to the extension directory"
        ));
    }
    if parsed
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(format!(
            "path {relative:?} must not contain '.' or '..' components"
        ));
    }
    let joined = root.join(parsed);
    let canonical = std::fs::canonicalize(&joined)
        .map_err(|error| format!("could not inspect {relative:?}: {error}"))?;
    if !canonical.starts_with(root) {
        return Err(format!(
            "path {relative:?} resolves outside the extension directory"
        ));
    }
    let file = std::fs::File::open(&canonical)
        .map_err(|error| format!("could not open {relative:?}: {error}"))?;
    let metadata = file
        .metadata()
        .map_err(|error| format!("could not inspect {relative:?}: {error}"))?;
    if !metadata.is_file() {
        return Err(format!("{relative:?} is not a regular file"));
    }
    if metadata.len() > MAX_READ_BYTES as u64 {
        return Err(format!(
            "{relative:?} is larger than {MAX_READ_BYTES} bytes"
        ));
    }
    let mut bytes = Vec::new();
    file.take(MAX_READ_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {relative:?}: {error}"))?;
    if bytes.len() > MAX_READ_BYTES {
        return Err(format!(
            "{relative:?} is larger than {MAX_READ_BYTES} bytes"
        ));
    }
    String::from_utf8(bytes).map_err(|_| format!("{relative:?} is not valid UTF-8"))
}

#[derive(Deserialize)]
struct RunRequest {
    program: String,
    #[serde(default)]
    args: Vec<String>,
}

fn host_run(payload: &str, deadline: Instant) -> String {
    match run_host_command(payload, deadline) {
        Ok(value) => json!({ "ok": true, "value": value }).to_string(),
        Err(error) => json!({ "ok": false, "error": error }).to_string(),
    }
}

fn validate_program(program: &str) -> Result<(), String> {
    validate_absolute_path(program, "program")?;
    if Path::new(program)
        .components()
        .any(|component| matches!(component, Component::CurDir | Component::ParentDir))
    {
        return Err(format!(
            "program {program:?} must not contain '.' or '..' components"
        ));
    }
    if program.chars().any(char::is_control) {
        return Err(format!("program {program:?} contains control characters"));
    }
    Ok(())
}

fn run_host_command(payload: &str, deadline: Instant) -> Result<Value, String> {
    let request: RunRequest =
        serde_json::from_str(payload).map_err(|error| format!("invalid run request: {error}"))?;
    validate_program(&request.program)?;
    if request.args.len() > MAX_ARGS {
        return Err(format!("program may have at most {MAX_ARGS} arguments"));
    }
    for (index, arg) in request.args.iter().enumerate() {
        if arg.len() > MAX_ARG_BYTES {
            return Err(format!(
                "argument {index} is longer than {MAX_ARG_BYTES} bytes"
            ));
        }
        if arg.contains('\0') {
            return Err(format!("argument {index} contains a NUL byte"));
        }
    }
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err("timed out before the command could start".to_owned());
    }
    let mut command = Process::new(&request.program);
    command
        .args(&request.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    use std::os::unix::process::CommandExt;
    command.process_group(0);
    // If the helper is killed (for example by the panel's backstop timeout),
    // ask the kernel to kill the direct child too. The helper normally kills
    // the whole child process group itself before exiting.
    // SAFETY: `pre_exec` only calls async-signal-safe `prctl` between fork and
    // exec, as required by the standard library.
    unsafe {
        command.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            Ok(())
        });
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("could not start {}: {error}", request.program))?;
    let pid = child.id() as i32;
    let kill_group = || {
        // SAFETY: kill only signals the process group created for this child.
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    };
    let Some(stdout) = child.stdout.take() else {
        kill_group();
        let _ = child.wait();
        return Err(format!("could not capture stdout of {}", request.program));
    };
    let Some(stderr) = child.stderr.take() else {
        kill_group();
        let _ = child.wait();
        return Err(format!("could not capture stderr of {}", request.program));
    };
    let (out_tx, out_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = out_tx.send(read_bounded(stdout, MAX_OUTPUT_BYTES, "stdout"));
    });
    let (err_tx, err_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = err_tx.send(read_bounded(stderr, MAX_OUTPUT_BYTES, "stderr"));
    });

    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    kill_group();
                    let _ = child.wait();
                    return Err(format!("{} timed out", request.program));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(error) => {
                kill_group();
                let _ = child.wait();
                return Err(format!("could not wait for {}: {error}", request.program));
            }
        }
    };
    let stdout_bytes = match out_rx.recv_timeout(IO_GRACE) {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(error)) => {
            kill_group();
            return Err(error);
        }
        Err(_) => {
            kill_group();
            return Err(format!("{} did not close stdout", request.program));
        }
    };
    let stderr_bytes = match err_rx.recv_timeout(IO_GRACE) {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(error)) => {
            kill_group();
            return Err(error);
        }
        Err(_) => {
            kill_group();
            return Err(format!("{} did not close stderr", request.program));
        }
    };
    Ok(json!({
        "success": status.success(),
        "code": status.code(),
        "stdout": String::from_utf8_lossy(&stdout_bytes),
        "stderr": String::from_utf8_lossy(&stderr_bytes),
    }))
}

fn read_bounded(mut reader: impl Read, limit: usize, stream: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let read = match reader.read(&mut buf) {
            Ok(0) => return Ok(out),
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(format!("could not read program {stream}: {error}")),
        };
        if out.len() + read > limit {
            return Err(format!(
                "program wrote more than {} KiB to {stream}",
                limit / 1024
            ));
        }
        out.extend_from_slice(&buf[..read]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request_for(
        dir: &Path,
        op: &str,
        source: &str,
        handler: Option<&str>,
        timeout_ms: u64,
    ) -> String {
        json!({
            "protocol": 1,
            "op": op,
            "extension": "org.example.js",
            "extension_dir": dir.to_string_lossy(),
            "language": "zh-Hans",
            "handler": handler,
            "item": if op == "action" { Some("go") } else { None },
            "values": { "count": 2 },
            "source": source,
            "timeout_ms": timeout_ms,
        })
        .to_string()
    }

    fn request(op: &str, source: &str, handler: Option<&str>, timeout_ms: u64) -> String {
        request_for(&std::env::temp_dir(), op, source, handler, timeout_ms)
    }

    fn response_json(response: &str) -> Value {
        serde_json::from_str(response).unwrap()
    }

    #[test]
    fn describe_returns_pages_from_js() {
        let source = r#"
            panel.describe = (values, context) => ({
              pages: [{
                id: "main",
                title: "Main",
                sections: [{ items: [
                  { id: "count", type: "slider", title: "Count", min: 0, max: 10, default: 0 },
                  { id: "go", type: "action", title: "Go", handler: "bump" }
                ] }]
              }]
            });
        "#;
        let response = execute(&request("describe", source, None, 2000));
        let value = response_json(&response);
        assert_eq!(value["pages"][0]["id"], "main");
    }

    #[test]
    fn extension_identity_is_read_only() {
        let source = r#"
            panel.describe = () => {
              let threw = false;
              try { panel.extension = "changed"; } catch (_) { threw = true; }
              return { pages: [{ id: "main", title: "Main", sections: [{ items: [
                { id: "ext", type: "info", title: "Ext", value: panel.extension },
                { id: "readonly", type: "info", title: "RO", value: String(threw) }
              ] }] }] };
            };
        "#;
        let response = execute(&request("describe", source, None, 2000));
        let value = response_json(&response);
        assert_eq!(
            value["pages"][0]["sections"][0]["items"][0]["value"],
            "org.example.js"
        );
        assert_eq!(
            value["pages"][0]["sections"][0]["items"][1]["value"],
            "true"
        );
    }

    #[test]
    fn language_is_exposed_and_read_only() {
        let source = r#"
            panel.describe = () => {
              let threw = false;
              try { panel.language = "en"; } catch (_) { threw = true; }
              return { pages: [{ id: "main", title: "Main", sections: [{ items: [
                { id: "lang", type: "info", title: "Lang", value: panel.language },
                { id: "readonly", type: "info", title: "RO", value: String(threw) }
              ] }] }] };
            };
        "#;
        let response = execute(&request("describe", source, None, 2000));
        let value = response_json(&response);
        assert_eq!(
            value["pages"][0]["sections"][0]["items"][0]["value"],
            "zh-Hans"
        );
        assert_eq!(
            value["pages"][0]["sections"][0]["items"][1]["value"],
            "true"
        );
    }

    #[test]
    fn action_uses_values_and_context() {
        let source = r#"
            panel.actions.bump = (values, context) => ({
              ok: true,
              message: context.item + ":" + (Number(values.count) + 1),
              values: { count: Number(values.count) + 1 }
            });
        "#;
        let response = execute(&request("action", source, Some("bump"), 2000));
        let value = response_json(&response);
        assert_eq!(value["message"], "go:3");
        assert_eq!(value["values"]["count"], 3.0);
    }

    #[test]
    fn host_api_reads_files_inside_the_extension_only() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::write(root.join("note.txt"), "hello from file").unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret.txt"), "secret").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.path().join("secret.txt"), root.join("escape.txt"))
            .unwrap();

        let source = r#"
            panel.describe = () => {
              const text = panel.readText("note.txt");
              const ran = panel.run("/bin/echo", ["hello", "world"]);
              panel.log("from js", { count: 1 });
              return { pages: [{
                id: "main", title: "Main", sections: [{ items: [
                  { id: "text", type: "info", title: "Text", value: text },
                  { id: "echo", type: "info", title: "Echo", value: ran.stdout.trim() },
                  { id: "code", type: "info", title: "Code", value: String(ran.code) }
                ] }]
              }] };
            };
        "#;
        let response = execute(&request_for(&root, "describe", source, None, 3000));
        let value = response_json(&response);
        assert_eq!(
            value["pages"][0]["sections"][0]["items"][0]["value"],
            "hello from file"
        );
        assert_eq!(
            value["pages"][0]["sections"][0]["items"][1]["value"],
            "hello world"
        );
        assert_eq!(value["pages"][0]["sections"][0]["items"][2]["value"], "0");

        let source = r#"
            panel.describe = () => {
              panel.readText("escape.txt");
              return { pages: [] };
            };
        "#;
        let response = execute(&request_for(&root, "describe", source, None, 2000));
        assert!(
            response_json(&response)["error"]
                .as_str()
                .unwrap()
                .contains("outside")
        );

        let source = r#"
            panel.describe = () => {
              panel.readText("/etc/hostname");
              return { pages: [] };
            };
        "#;
        let response = execute(&request_for(&root, "describe", source, None, 2000));
        assert!(
            response_json(&response)["error"]
                .as_str()
                .unwrap()
                .contains("relative")
        );

        let source = r#"
            panel.describe = () => {
              panel.readText("../secret.txt");
              return { pages: [] };
            };
        "#;
        let response = execute(&request_for(&root, "describe", source, None, 2000));
        assert!(
            response_json(&response)["error"]
                .as_str()
                .unwrap()
                .contains("..")
        );
    }

    #[test]
    fn host_api_rejects_bad_run_requests_and_missing_handlers() {
        let source = r#"
            panel.describe = () => {
              panel.run("echo", ["x"]);
              return { pages: [] };
            };
        "#;
        let response = execute(&request("describe", source, None, 2000));
        assert!(
            response_json(&response)["error"]
                .as_str()
                .unwrap()
                .contains("absolute")
        );

        let source = r#"
            panel.describe = () => {
              panel.run("/bin/echo", "not-an-array");
              return { pages: [] };
            };
        "#;
        let response = execute(&request("describe", source, None, 2000));
        assert!(
            response_json(&response)["error"]
                .as_str()
                .unwrap()
                .contains("array")
        );

        let source = "panel.describe = () => ({ pages: [] });";
        let response = execute(&request("action", source, Some("missing"), 2000));
        assert!(
            response_json(&response)["error"]
                .as_str()
                .unwrap()
                .contains("panel.actions")
        );
    }

    #[test]
    fn host_run_times_out_and_kills_the_process_group() {
        let dir = tempfile::tempdir().unwrap();
        let source = r#"
            panel.describe = () => {
              panel.run("/bin/sh", ["-c", "sleep 5"]);
              return { pages: [] };
            };
        "#;
        let started = Instant::now();
        let response = execute(&request_for(dir.path(), "describe", source, None, 150));
        let value = response_json(&response);
        assert!(value["error"].as_str().is_some(), "{value}");
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn infinite_loop_is_interrupted_by_the_deadline() {
        let source = "panel.describe = () => { while (true) {} };";
        let started = Instant::now();
        let response = execute(&request("describe", source, None, 100));
        let value = response_json(&response);
        assert!(value["error"].as_str().is_some(), "{value}");
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn memory_limit_and_missing_source_are_errors() {
        let source = r#"
            panel.describe = () => {
              const data = [];
              for (let i = 0; i < 1000000; i++) data.push("x".repeat(256));
              return { pages: [] };
            };
        "#;
        let response = execute(&request("describe", source, None, 5000));
        assert!(response_json(&response)["error"].as_str().is_some());

        let response = execute(
            &json!({
                "protocol": 1, "op": "describe", "extension": "x",
                "extension_dir": std::env::temp_dir(), "values": {}
            })
            .to_string(),
        );
        assert!(
            response_json(&response)["error"]
                .as_str()
                .unwrap()
                .contains("source")
        );
    }

    #[test]
    fn oversized_or_invalid_requests_are_errors() {
        assert!(response_json(&execute("not json"))["error"].is_string());
        let response = execute(
            &json!({
                "protocol": 2, "op": "describe", "extension": "x",
                "extension_dir": "/tmp/x", "source": "panel.describe = () => ({pages: []});"
            })
            .to_string(),
        );
        assert!(
            response_json(&response)["error"]
                .as_str()
                .unwrap()
                .contains("protocol")
        );
    }
}
