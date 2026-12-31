//! End-to-end check for the separate QuickJS helper process.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use denial_panel::platform::extensions::{Extension, Source, read_manifest_file};
use denial_panel::platform::manifest::parse_manifest;
use denial_panel::platform::script;
use serde_json::{Value, json};

#[test]
fn quickjs_example_runs_through_the_helper_process() {
    let helper = env!("CARGO_BIN_EXE_denial-panel-js");
    let state = tempfile::tempdir().unwrap();
    // SAFETY: this integration test binary contains only this test, which sets
    // these variables before spawning any helper process.
    unsafe {
        std::env::set_var("DENIAL_PANEL_JS_HELPER", helper);
        std::env::set_var("XDG_STATE_HOME", state.path());
    }

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/scripted-js");
    let manifest = read_manifest_file(&root.join("extension.json")).unwrap();
    let mut extension = Extension {
        manifest,
        root,
        source: Source::User,
    };
    let pages =
        script::describe(&extension, BTreeMap::new(), "en", Duration::from_secs(5)).unwrap();
    assert_eq!(pages.len(), 1);
    let log_path = state
        .path()
        .join("denial-panel/extensions/org.example.scripted-js/script.log");
    let log = std::fs::read_to_string(&log_path).unwrap();
    assert!(log.contains("scripted-js loaded for"), "{log}");
    assert!(log.contains("[describe]"), "{log}");
    assert_eq!(pages[0].id, "main");
    assert!(pages[0].sections.iter().any(|section| {
        section.items.iter().any(|item| {
            item.id == "note"
                && matches!(
                    &item.widget,
                    denial_panel::platform::manifest::Widget::Info { value }
                        if value
                            .resolve(denial_look::words::Language::English)
                            .starts_with("This text file ships with the extension")
                )
        })
    }));
    let chinese = script::describe(
        &extension,
        BTreeMap::new(),
        "zh-Hans",
        Duration::from_secs(5),
    )
    .unwrap();
    assert_eq!(
        chinese[0]
            .title
            .resolve(denial_look::words::Language::Chinese),
        "JS 脚本扩展"
    );
    assert!(chinese[0].sections.iter().any(|section| {
        section.items.iter().any(|item| {
            item.id == "summary"
                && matches!(
                    &item.widget,
                    denial_panel::platform::manifest::Widget::Info { value }
                        if value
                            .resolve(denial_look::words::Language::Chinese)
                            .contains("模式")
                )
        })
    }));
    extension.manifest.pages = pages;

    let bumped = script::action(
        &extension,
        "bump",
        "bump",
        BTreeMap::new(),
        "en",
        Duration::from_secs(5),
    )
    .unwrap();
    assert_eq!(bumped.values.get("count"), Some(&json!(1.0)));
    assert!(bumped.message.is_some());

    let bumped_zh = script::action(
        &extension,
        "bump",
        "bump",
        BTreeMap::new(),
        "zh-Hans",
        Duration::from_secs(5),
    )
    .unwrap();
    assert_eq!(bumped_zh.message.as_deref(), Some("计数现在是 1"));

    let state_file = state
        .path()
        .join("denial-panel/extensions/org.example.scripted-js/state.json");
    let saved: Value = serde_json::from_slice(&std::fs::read(&state_file).unwrap()).unwrap();
    assert_eq!(saved["schema_version"], 1);
    assert_eq!(saved["values"]["lastCount"], 1);

    let echoed = script::action(
        &extension,
        "echo",
        "echo",
        BTreeMap::new(),
        "en",
        Duration::from_secs(5),
    )
    .unwrap();
    assert_eq!(echoed.message.as_deref(), Some("hello from panel.run"));
    let log = std::fs::read_to_string(&log_path).unwrap();
    assert!(log.contains("echo action completed"), "{log}");
    assert!(log.contains("[action]"), "{log}");

    // Logs written before a failure are forwarded to the log file and included
    // in the error returned to the panel.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("main.js"),
        "console.log('before failing'); throw new Error('boom');",
    )
    .unwrap();
    let manifest = parse_manifest(
        &serde_json::to_vec(&json!({
            "schema_version": 1,
            "id": "org.example.fail",
            "name": "Fail",
            "script": { "engine": "quickjs", "entry": "main.js" }
        }))
        .unwrap(),
    )
    .unwrap();
    let fail_extension = Extension {
        manifest,
        root: dir.path().to_path_buf(),
        source: Source::User,
    };
    let error = script::describe(
        &fail_extension,
        BTreeMap::new(),
        "en",
        Duration::from_secs(5),
    )
    .unwrap_err();
    assert!(error.contains("boom"), "{error}");
    assert!(error.contains("before failing"), "{error}");
    let fail_log = state
        .path()
        .join("denial-panel/extensions/org.example.fail/script.log");
    let log = std::fs::read_to_string(fail_log).unwrap();
    assert!(log.contains("before failing"), "{log}");
    assert!(log.contains("[describe]"), "{log}");

    // The helper enforces its own deadline and returns an error response well
    // before the panel's backstop timeout kills the process group.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("main.js"),
        "panel.describe = () => { while (true) {} };",
    )
    .unwrap();
    let manifest = parse_manifest(
        &serde_json::to_vec(&json!({
            "schema_version": 1,
            "id": "org.example.loop",
            "name": "Loop",
            "script": { "engine": "quickjs", "entry": "main.js" }
        }))
        .unwrap(),
    )
    .unwrap();
    let loop_extension = Extension {
        manifest,
        root: dir.path().to_path_buf(),
        source: Source::User,
    };
    let started = Instant::now();
    let error = script::describe(
        &loop_extension,
        BTreeMap::new(),
        "en",
        Duration::from_millis(100),
    )
    .unwrap_err();
    assert!(
        error.contains("interrupted") || error.contains("script error"),
        "{error}"
    );
    assert!(started.elapsed() < Duration::from_secs(2));

    // A relative override is rejected instead of searching the PATH.
    // SAFETY: same single-test process as above.
    unsafe {
        std::env::set_var("DENIAL_PANEL_JS_HELPER", "relative-helper");
    }
    let error =
        script::describe(&extension, BTreeMap::new(), "en", Duration::from_secs(1)).unwrap_err();
    assert!(error.contains("absolute"), "{error}");
}
