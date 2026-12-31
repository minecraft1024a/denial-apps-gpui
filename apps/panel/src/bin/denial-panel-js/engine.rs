//! QuickJS execution for the `denial-panel-js` helper.
//!
//! The script is evaluated in a fresh QuickJS runtime with a memory limit, a
//! stack limit and a deadline interrupt handler. The only host capabilities
//! exposed to JavaScript are the explicit functions documented in
//! `apps/panel/docs/plugins.md`: logging, extension-local `readText`, direct
//! absolute-program `run`, per-extension `storage`, `getenv`, `paths`,
//! `readFile` / `writeFile`, and read-only `extension`, `extensionDir` and
//! `language`. There is no Node.js API, no module loader and no implicit
//! filesystem, process or network access.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command as Process, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use rquickjs::{CatchResultExt, Context, Function, Runtime};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const MAX_REQUEST_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_SOURCE_BYTES: usize = 512 * 1024;
pub const MAX_MEMORY_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_STACK_BYTES: usize = 512 * 1024;
pub const MAX_READ_BYTES: usize = 256 * 1024;
pub const MAX_OUTPUT_BYTES: usize = 256 * 1024;
pub const MAX_INPUT_BYTES: usize = 1024 * 1024;
pub const MAX_LOG_BYTES: usize = 4096;
pub const MAX_ARGS: usize = 64;
pub const MAX_ARG_BYTES: usize = 4096;
pub const MAX_ENV: usize = 64;
pub const MAX_ENV_KEY_BYTES: usize = 256;
pub const MAX_ENV_VALUE_BYTES: usize = 4096;
pub const MAX_STORAGE_BYTES: usize = 256 * 1024;
pub const MAX_STORAGE_KEYS: usize = 256;
pub const MAX_STORAGE_KEY_BYTES: usize = 128;
pub const MAX_ERROR_BYTES: usize = 16 * 1024;
const DEFAULT_TIMEOUT_MS: u64 = 5000;
const MAX_TIMEOUT_MS: u64 = 120_000;
const IO_GRACE: Duration = Duration::from_secs(1);
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Paths {
    #[serde(default)]
    pub home: Option<String>,
    #[serde(default)]
    pub data: String,
    #[serde(default)]
    pub config: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub cache: String,
}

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
    #[serde(default)]
    pub paths: Paths,
    #[serde(default)]
    pub state_file: String,
}

fn default_language() -> String {
    "en".to_owned()
}

const PRELUDE: &str = r#"(function () {
  "use strict";
  const hostLog = globalThis.__hostLog;
  const hostReadText = globalThis.__hostReadText;
  const hostRun = globalThis.__hostRun;
  const hostStorage = globalThis.__hostStorage;
  const hostGetenv = globalThis.__hostGetenv;
  const hostReadFile = globalThis.__hostReadFile;
  const hostWriteFile = globalThis.__hostWriteFile;
  const extension = String(globalThis.__panelExtension);
  const extensionDir = String(globalThis.__panelExtensionDir);
  const language = String(globalThis.__panelLanguage);
  const paths = Object.freeze(JSON.parse(String(globalThis.__panelPaths)));
  delete globalThis.__hostLog;
  delete globalThis.__hostReadText;
  delete globalThis.__hostRun;
  delete globalThis.__hostStorage;
  delete globalThis.__hostGetenv;
  delete globalThis.__hostReadFile;
  delete globalThis.__hostWriteFile;
  delete globalThis.__panelExtension;
  delete globalThis.__panelExtensionDir;
  delete globalThis.__panelLanguage;
  delete globalThis.__panelPaths;

  function result(raw) {
    const parsed = JSON.parse(raw);
    if (!parsed || parsed.ok !== true) {
      throw new Error(parsed && typeof parsed.error === "string" ? parsed.error : "host call failed");
    }
    return parsed;
  }

  function unwrap(raw) {
    return result(raw).value;
  }

  function requireString(value, what) {
    if (typeof value !== "string") {
      throw new TypeError(what + " must be a string");
    }
  }

  function requireKey(key) {
    requireString(key, "panel.storage key");
    if (key.length === 0) {
      throw new TypeError("panel.storage key must not be empty");
    }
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

  const storage = Object.freeze({
    get(key) {
      requireKey(key);
      const response = unwrap(hostStorage(JSON.stringify({ op: "get", key })));
      return response.found ? response.value : undefined;
    },
    set(key, value) {
      requireKey(key);
      if (value === undefined) {
        throw new TypeError("panel.storage.set value must be JSON-serializable");
      }
      const valueText = JSON.stringify(value);
      if (typeof valueText !== "string") {
        throw new TypeError("panel.storage.set value must be JSON-serializable");
      }
      unwrap(hostStorage(JSON.stringify({ op: "set", key, value: valueText })));
    },
    delete(key) {
      requireKey(key);
      unwrap(hostStorage(JSON.stringify({ op: "delete", key })));
    },
    keys() {
      return unwrap(hostStorage(JSON.stringify({ op: "keys" })));
    },
  });

  const panel = {
    actions: Object.create(null),
    log(...args) {
      hostLog(args.map(formatArg).join(" "));
    },
    readText(path) {
      requireString(path, "panel.readText path");
      return unwrap(hostReadText(path));
    },
    readFile(path) {
      requireString(path, "panel.readFile path");
      return unwrap(hostReadFile(path));
    },
    writeFile(path, text) {
      requireString(path, "panel.writeFile path");
      requireString(text, "panel.writeFile text");
      unwrap(hostWriteFile(JSON.stringify({ path, text })));
    },
    getenv(name) {
      requireString(name, "panel.getenv name");
      return unwrap(hostGetenv(name));
    },
    storage,
    run(program, args, options) {
      requireString(program, "panel.run program");
      if (args !== undefined && !Array.isArray(args)) {
        throw new TypeError("panel.run args must be an array");
      }
      const payload = {
        program,
        args: (args || []).map(String),
      };
      if (options !== undefined && options !== null) {
        if (typeof options !== "object" || Array.isArray(options)) {
          throw new TypeError("panel.run options must be an object");
        }
        for (const key of Object.keys(options)) {
          if (key !== "input" && key !== "cwd" && key !== "env" && key !== "timeoutMs") {
            throw new TypeError("unknown panel.run option " + JSON.stringify(key));
          }
        }
        if (options.input !== undefined) {
          requireString(options.input, "panel.run input");
          payload.input = options.input;
        }
        if (options.cwd !== undefined) {
          requireString(options.cwd, "panel.run cwd");
          payload.cwd = options.cwd;
        }
        if (options.env !== undefined) {
          if (!options.env || typeof options.env !== "object" || Array.isArray(options.env)) {
            throw new TypeError("panel.run env must be an object");
          }
          const env = {};
          for (const [key, value] of Object.entries(options.env)) {
            requireString(value, "panel.run env value");
            env[key] = value;
          }
          payload.env = env;
        }
        if (options.timeoutMs !== undefined) {
          if (
            typeof options.timeoutMs !== "number" ||
            !Number.isFinite(options.timeoutMs) ||
            !Number.isInteger(options.timeoutMs)
          ) {
            throw new TypeError("panel.run timeoutMs must be an integer");
          }
          payload.timeoutMs = options.timeoutMs;
        }
      }
      return unwrap(hostRun(JSON.stringify(payload)));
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
  Object.defineProperty(panel, "paths", {
    value: paths,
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
  const consoleObject = Object.freeze({
    log: (...args) => panel.log(...args),
    info: (...args) => panel.log(...args),
    debug: (...args) => panel.log(...args),
    warn: (...args) => panel.log(...args),
    error: (...args) => panel.log(...args),
  });
  Object.defineProperty(globalThis, "console", {
    value: consoleObject,
    writable: false,
    configurable: false,
    enumerable: false,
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

    let paths_json = serde_json::to_string(&request.paths)
        .map_err(|error| format!("could not encode paths: {error}"))?;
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
        let state_file = request.state_file.clone();
        let storage_fn = Function::new(ctx.clone(), move |payload: String| -> String {
            host_storage(&state_file, &payload)
        })
        .map_err(|error| format!("could not create host storage function: {error}"))?;
        let getenv_fn = Function::new(ctx.clone(), |name: String| -> String { host_getenv(&name) })
            .map_err(|error| format!("could not create host getenv function: {error}"))?;
        let read_file_fn = Function::new(ctx.clone(), |path: String| -> String {
            host_read_file(&path)
        })
        .map_err(|error| format!("could not create host readFile function: {error}"))?;
        let write_file_fn = Function::new(ctx.clone(), |payload: String| -> String {
            host_write_file(&payload)
        })
        .map_err(|error| format!("could not create host writeFile function: {error}"))?;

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
            .set("__hostStorage", storage_fn)
            .map_err(|error| format!("could not expose host storage function: {error}"))?;
        globals
            .set("__hostGetenv", getenv_fn)
            .map_err(|error| format!("could not expose host getenv function: {error}"))?;
        globals
            .set("__hostReadFile", read_file_fn)
            .map_err(|error| format!("could not expose host readFile function: {error}"))?;
        globals
            .set("__hostWriteFile", write_file_fn)
            .map_err(|error| format!("could not expose host writeFile function: {error}"))?;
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
        globals
            .set("__panelPaths", paths_json)
            .map_err(|error| format!("could not expose paths: {error}"))?;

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

fn validate_absolute_file_path(path: &str, what: &str) -> Result<(), String> {
    validate_absolute_path(path, what)?;
    if Path::new(path)
        .components()
        .any(|component| matches!(component, Component::CurDir | Component::ParentDir))
    {
        return Err(format!(
            "{what} {path:?} must not contain '.' or '..' components"
        ));
    }
    if path.chars().any(char::is_control) {
        return Err(format!("{what} {path:?} contains control characters"));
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
    read_text_file(&canonical, relative)
}

fn read_text_file(path: &Path, label: &str) -> Result<String, String> {
    let file =
        std::fs::File::open(path).map_err(|error| format!("could not open {label:?}: {error}"))?;
    let metadata = file
        .metadata()
        .map_err(|error| format!("could not inspect {label:?}: {error}"))?;
    if !metadata.is_file() {
        return Err(format!("{label:?} is not a regular file"));
    }
    if metadata.len() > MAX_READ_BYTES as u64 {
        return Err(format!("{label:?} is larger than {MAX_READ_BYTES} bytes"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_READ_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {label:?}: {error}"))?;
    if bytes.len() > MAX_READ_BYTES {
        return Err(format!("{label:?} is larger than {MAX_READ_BYTES} bytes"));
    }
    String::from_utf8(bytes).map_err(|_| format!("{label:?} is not valid UTF-8"))
}

fn host_read_file(path: &str) -> String {
    match read_user_text(path) {
        Ok(text) => json!({ "ok": true, "value": text }).to_string(),
        Err(error) => json!({ "ok": false, "error": error }).to_string(),
    }
}

fn read_user_text(path: &str) -> Result<String, String> {
    validate_absolute_file_path(path, "path")?;
    let canonical = std::fs::canonicalize(path)
        .map_err(|error| format!("could not inspect {path:?}: {error}"))?;
    read_text_file(&canonical, path)
}

#[derive(Deserialize)]
struct WriteFileRequest {
    path: String,
    text: String,
}

fn host_write_file(payload: &str) -> String {
    match write_user_text(payload) {
        Ok(()) => json!({ "ok": true, "value": null }).to_string(),
        Err(error) => json!({ "ok": false, "error": error }).to_string(),
    }
}

fn write_user_text(payload: &str) -> Result<(), String> {
    let request: WriteFileRequest = serde_json::from_str(payload)
        .map_err(|error| format!("invalid writeFile request: {error}"))?;
    validate_absolute_file_path(&request.path, "path")?;
    if request.text.len() > MAX_READ_BYTES {
        return Err(format!("text is larger than {MAX_READ_BYTES} bytes"));
    }
    let path = Path::new(&request.path);
    let parent = path
        .parent()
        .ok_or_else(|| format!("path {:?} has no parent directory", request.path))?;
    let file_name = path
        .file_name()
        .ok_or_else(|| format!("path {:?} does not name a file", request.path))?;
    let parent = std::fs::canonicalize(parent)
        .map_err(|error| format!("could not inspect parent of {:?}: {error}", request.path))?;
    if !parent.is_dir() {
        return Err(format!("parent of {:?} is not a directory", request.path));
    }
    let target = parent.join(file_name);
    let permissions = match std::fs::symlink_metadata(&target) {
        Ok(metadata) => {
            if !metadata.file_type().is_file() {
                return Err(format!(
                    "path {:?} must be a regular file, not a symlink or directory",
                    request.path
                ));
            }
            Some(metadata.permissions())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => {
            return Err(format!("could not inspect {:?}: {error}", request.path));
        }
    };
    let temporary = unique_temp_path(&parent, "write");
    let result = (|| -> std::io::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true).mode(0o600);
        let mut file = options.open(&temporary)?;
        file.write_all(request.text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        if let Some(permissions) = permissions {
            std::fs::set_permissions(&temporary, permissions)?;
        }
        std::fs::rename(&temporary, &target)
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!("could not write {:?}: {error}", request.path));
    }
    Ok(())
}

fn unique_temp_path(parent: &Path, purpose: &str) -> PathBuf {
    let count = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    parent.join(format!(
        ".denial-panel-{purpose}-{}-{count}.tmp",
        std::process::id()
    ))
}

fn host_getenv(name: &str) -> String {
    match get_env(name) {
        Ok(value) => json!({ "ok": true, "value": value }).to_string(),
        Err(error) => json!({ "ok": false, "error": error }).to_string(),
    }
}

fn get_env(name: &str) -> Result<Option<String>, String> {
    if name.is_empty() {
        return Err("environment variable name must not be empty".to_owned());
    }
    if name.len() > MAX_ENV_KEY_BYTES {
        return Err(format!(
            "environment variable name is longer than {MAX_ENV_KEY_BYTES} bytes"
        ));
    }
    if name.contains('\0') || name.contains('=') {
        return Err("environment variable name must not contain NUL or '='".to_owned());
    }
    Ok(std::env::var_os(name).map(|value| value.to_string_lossy().into_owned()))
}

#[derive(Deserialize, Serialize)]
struct StorageFile {
    schema_version: u32,
    #[serde(default)]
    values: BTreeMap<String, Value>,
}

impl Default for StorageFile {
    fn default() -> Self {
        Self {
            schema_version: 1,
            values: BTreeMap::new(),
        }
    }
}

#[derive(Deserialize)]
struct StorageRequest {
    op: String,
    #[serde(default)]
    key: String,
    #[serde(default)]
    value: Option<String>,
}

fn validate_storage_key(key: &str) -> Result<(), String> {
    if key.is_empty() {
        return Err("storage key must not be empty".to_owned());
    }
    if key.len() > MAX_STORAGE_KEY_BYTES {
        return Err(format!(
            "storage key is longer than {MAX_STORAGE_KEY_BYTES} bytes"
        ));
    }
    if key.chars().any(char::is_control) {
        return Err("storage key contains control characters".to_owned());
    }
    Ok(())
}

fn storage_load(path: &Path) -> Result<BTreeMap<String, Value>, String> {
    if path.as_os_str().is_empty() {
        return Err("no state file was provided for this extension".to_owned());
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(BTreeMap::new());
        }
        Err(error) => return Err(format!("could not read {}: {error}", path.display())),
    };
    if bytes.len() > MAX_STORAGE_BYTES {
        return Err(format!(
            "{} is larger than {MAX_STORAGE_BYTES} bytes",
            path.display()
        ));
    }
    let file: StorageFile = serde_json::from_slice(&bytes)
        .map_err(|error| format!("{} is not valid storage JSON: {error}", path.display()))?;
    if file.schema_version != 1 {
        return Err(format!(
            "{} has storage schema version {} (expected 1)",
            path.display(),
            file.schema_version
        ));
    }
    if file.values.len() > MAX_STORAGE_KEYS {
        return Err(format!(
            "{} has more than {MAX_STORAGE_KEYS} keys",
            path.display()
        ));
    }
    for key in file.values.keys() {
        validate_storage_key(key)?;
    }
    Ok(file.values)
}

fn storage_save(path: &Path, values: &BTreeMap<String, Value>) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("no state file was provided for this extension".to_owned());
    }
    if values.len() > MAX_STORAGE_KEYS {
        return Err(format!("storage may hold at most {MAX_STORAGE_KEYS} keys"));
    }
    for key in values.keys() {
        validate_storage_key(key)?;
    }
    let file = StorageFile {
        schema_version: 1,
        values: values.clone(),
    };
    let bytes =
        serde_json::to_vec(&file).map_err(|error| format!("could not encode storage: {error}"))?;
    if bytes.len() > MAX_STORAGE_BYTES {
        return Err(format!("storage is larger than {MAX_STORAGE_BYTES} bytes"));
    }
    let parent = path
        .parent()
        .ok_or_else(|| format!("{} has no parent directory", path.display()))?;
    std::fs::create_dir_all(parent)
        .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    let temporary = unique_temp_path(parent, "state");
    let result = (|| -> std::io::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true).mode(0o600);
        let mut file = options.open(&temporary)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temporary, path)
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!("could not save {}: {error}", path.display()));
    }
    Ok(())
}

fn host_storage(state_file: &str, payload: &str) -> String {
    match storage_op(Path::new(state_file), payload) {
        Ok(value) => json!({ "ok": true, "value": value }).to_string(),
        Err(error) => json!({ "ok": false, "error": error }).to_string(),
    }
}

fn storage_op(path: &Path, payload: &str) -> Result<Value, String> {
    let request: StorageRequest = serde_json::from_str(payload)
        .map_err(|error| format!("invalid storage request: {error}"))?;
    match request.op.as_str() {
        "get" => {
            validate_storage_key(&request.key)?;
            let values = storage_load(path)?;
            Ok(match values.get(&request.key) {
                Some(value) => json!({ "found": true, "value": value }),
                None => json!({ "found": false }),
            })
        }
        "set" => {
            validate_storage_key(&request.key)?;
            let value_text = request
                .value
                .ok_or_else(|| "storage set needs a value".to_owned())?;
            let value: Value = serde_json::from_str(&value_text)
                .map_err(|error| format!("storage value is not valid JSON: {error}"))?;
            let mut values = storage_load(path)?;
            if !values.contains_key(&request.key) && values.len() >= MAX_STORAGE_KEYS {
                return Err(format!("storage may hold at most {MAX_STORAGE_KEYS} keys"));
            }
            values.insert(request.key, value);
            storage_save(path, &values)?;
            Ok(Value::Null)
        }
        "delete" => {
            validate_storage_key(&request.key)?;
            let mut values = storage_load(path)?;
            if values.remove(&request.key).is_some() {
                storage_save(path, &values)?;
            }
            Ok(Value::Null)
        }
        "keys" => {
            let values = storage_load(path)?;
            Ok(Value::Array(
                values.into_keys().map(Value::String).collect(),
            ))
        }
        other => Err(format!("unknown storage operation {other:?}")),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RunRequest {
    program: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    input: Option<String>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    env: Option<BTreeMap<String, String>>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

fn host_run(payload: &str, deadline: Instant) -> String {
    match run_host_command(payload, deadline) {
        Ok(value) => json!({ "ok": true, "value": value }).to_string(),
        Err(error) => json!({ "ok": false, "error": error }).to_string(),
    }
}

fn validate_program(program: &str) -> Result<(), String> {
    validate_absolute_file_path(program, "program")
}

fn validate_env(env: &BTreeMap<String, String>) -> Result<(), String> {
    if env.len() > MAX_ENV {
        return Err(format!("env may have at most {MAX_ENV} entries"));
    }
    for (key, value) in env {
        if key.is_empty() {
            return Err("environment variable name must not be empty".to_owned());
        }
        if key.len() > MAX_ENV_KEY_BYTES {
            return Err(format!(
                "environment variable name is longer than {MAX_ENV_KEY_BYTES} bytes"
            ));
        }
        if key.contains('\0') || key.contains('=') {
            return Err("environment variable name must not contain NUL or '='".to_owned());
        }
        if value.len() > MAX_ENV_VALUE_BYTES {
            return Err(format!(
                "environment variable value is longer than {MAX_ENV_VALUE_BYTES} bytes"
            ));
        }
        if value.contains('\0') {
            return Err("environment variable value contains a NUL byte".to_owned());
        }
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
    if let Some(input) = &request.input
        && input.len() > MAX_INPUT_BYTES
    {
        return Err(format!("input is larger than {MAX_INPUT_BYTES} bytes"));
    }
    if let Some(cwd) = &request.cwd {
        validate_absolute_file_path(cwd, "cwd")?;
    }
    if let Some(env) = &request.env {
        validate_env(env)?;
    }
    let effective_deadline = match request.timeout_ms {
        Some(ms) => {
            if !(1..=MAX_TIMEOUT_MS).contains(&ms) {
                return Err(format!("timeoutMs must be between 1 and {MAX_TIMEOUT_MS}"));
            }
            deadline.min(Instant::now() + Duration::from_millis(ms))
        }
        None => deadline,
    };
    let remaining = effective_deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err("timed out before the command could start".to_owned());
    }
    let input_bytes = request.input.map(String::into_bytes);
    let mut command = Process::new(&request.program);
    command
        .args(&request.args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if input_bytes.is_some() {
        command.stdin(Stdio::piped());
    } else {
        command.stdin(Stdio::null());
    }
    if let Some(cwd) = request.cwd {
        command.current_dir(cwd);
    }
    if let Some(env) = request.env {
        command.envs(env);
    }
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
    if let Some(input) = input_bytes
        && let Some(mut stdin) = child.stdin.take()
    {
        std::thread::spawn(move || {
            let _ = stdin.write_all(&input);
            let _ = stdin.flush();
        });
    }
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
                if Instant::now() >= effective_deadline {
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
            "paths": {
                "home": "/tmp",
                "data": "/tmp/data",
                "config": "/tmp/config",
                "state": "/tmp/state",
                "cache": "/tmp/cache",
            },
            "state_file": dir.join("state.json").to_string_lossy(),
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
    fn language_and_paths_are_exposed_and_read_only() {
        let source = r#"
            panel.describe = () => {
              let threw = false;
              try { panel.language = "en"; } catch (_) { threw = true; }
              let pathsThrew = false;
              try { panel.paths = {}; } catch (_) { pathsThrew = true; }
              return { pages: [{ id: "main", title: "Main", sections: [{ items: [
                { id: "lang", type: "info", title: "Lang", value: panel.language },
                { id: "readonly", type: "info", title: "RO", value: String(threw) },
                { id: "home", type: "info", title: "Home", value: panel.paths.home },
                { id: "paths", type: "info", title: "Paths", value: String(pathsThrew) }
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
        assert_eq!(
            value["pages"][0]["sections"][0]["items"][2]["value"],
            "/tmp"
        );
        assert_eq!(
            value["pages"][0]["sections"][0]["items"][3]["value"],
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
    fn host_run_options_work_and_report_nonzero_exit() {
        let dir = tempfile::tempdir().unwrap();
        let source = r#"
            panel.describe = () => {
              const input = panel.run("/bin/cat", [], { input: "from stdin" });
              const cwd = panel.run("/bin/pwd", [], { cwd: "/tmp" });
              const env = panel.run("/bin/sh", ["-c", "printf %s \"$PANEL_TEST_VALUE\""], {
                env: { PANEL_TEST_VALUE: "from env" },
              });
              const failed = panel.run("/bin/false", []);
              return { pages: [{ id: "main", title: "Main", sections: [{ items: [
                { id: "input", type: "info", title: "Input", value: input.stdout },
                { id: "cwd", type: "info", title: "Cwd", value: cwd.stdout.trim() },
                { id: "env", type: "info", title: "Env", value: env.stdout },
                { id: "failed", type: "info", title: "Failed", value: String(failed.success) + ":" + String(failed.code) }
              ] }] }] };
            };
        "#;
        let response = execute(&request_for(dir.path(), "describe", source, None, 3000));
        let value = response_json(&response);
        assert_eq!(
            value["pages"][0]["sections"][0]["items"][0]["value"],
            "from stdin"
        );
        assert_eq!(
            value["pages"][0]["sections"][0]["items"][1]["value"],
            "/tmp"
        );
        assert_eq!(
            value["pages"][0]["sections"][0]["items"][2]["value"],
            "from env"
        );
        assert_eq!(
            value["pages"][0]["sections"][0]["items"][3]["value"],
            "false:1"
        );
    }

    #[test]
    fn host_storage_round_trips_and_is_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let source = r#"
            panel.describe = () => {
              panel.storage.set("last", { id: "wlan0" });
              const last = panel.storage.get("last");
              const keys = panel.storage.keys();
              panel.storage.delete("last");
              return { pages: [{ id: "main", title: "Main", sections: [{ items: [
                { id: "id", type: "info", title: "Id", value: last.id },
                { id: "keys", type: "info", title: "Keys", value: keys.join(",") },
                { id: "after", type: "info", title: "After", value: String(panel.storage.get("last")) }
              ] }] }] };
            };
        "#;
        let response = execute(&request_for(dir.path(), "describe", source, None, 2000));
        let value = response_json(&response);
        assert_eq!(
            value["pages"][0]["sections"][0]["items"][0]["value"],
            "wlan0"
        );
        assert_eq!(
            value["pages"][0]["sections"][0]["items"][1]["value"],
            "last"
        );
        assert_eq!(
            value["pages"][0]["sections"][0]["items"][2]["value"],
            "undefined"
        );
        let saved: Value =
            serde_json::from_slice(&std::fs::read(dir.path().join("state.json")).unwrap()).unwrap();
        assert_eq!(saved["schema_version"], 1);
        assert_eq!(saved["values"], json!({}));
    }

    #[test]
    fn host_file_api_reads_writes_and_rejects_bad_paths() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let target = root.join("config.txt");
        let target_text = target.to_string_lossy().replace('\\', "\\\\");
        let source = format!(
            r#"
            panel.describe = () => {{
              panel.writeFile("{target_text}", "hello file");
              const text = panel.readFile("{target_text}");
              return {{ pages: [{{ id: "main", title: "Main", sections: [{{ items: [
                {{ id: "text", type: "info", title: "Text", value: text }}
              ] }}] }}] }};
            }};
            "#
        );
        let response = execute(&request_for(&root, "describe", &source, None, 2000));
        let value = response_json(&response);
        assert_eq!(
            value["pages"][0]["sections"][0]["items"][0]["value"],
            "hello file"
        );
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "hello file");

        let source = r#"
            panel.describe = () => {
              panel.readFile("relative.txt");
              return { pages: [] };
            };
        "#;
        let response = execute(&request_for(&root, "describe", source, None, 2000));
        assert!(
            response_json(&response)["error"]
                .as_str()
                .unwrap()
                .contains("absolute")
        );
    }

    #[test]
    fn console_and_getenv_are_available() {
        let dir = tempfile::tempdir().unwrap();
        let source = r#"
            panel.describe = () => {
              console.log("console log works");
              return { pages: [{ id: "main", title: "Main", sections: [{ items: [
                { id: "path", type: "info", title: "Path", value: String(panel.getenv("PATH") !== null) }
              ] }] }] };
            };
        "#;
        let response = execute(&request_for(dir.path(), "describe", source, None, 2000));
        let value = response_json(&response);
        assert_eq!(
            value["pages"][0]["sections"][0]["items"][0]["value"],
            "true"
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
