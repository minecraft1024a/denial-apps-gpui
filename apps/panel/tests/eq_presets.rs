//! End-to-end check for the equalizer preset example: curve, slider-list,
//! text input, action writeback, dynamic page refresh and restart persistence.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use denial_panel::platform::extensions::{Extension, Source, read_manifest_file};
use denial_panel::platform::manifest::{Widget, parse_manifest};
use denial_panel::platform::script;
use denial_panel::platform::values::Values;
use serde_json::{Value, json};

#[test]
fn eq_presets_example_roundtrips_curve_text_and_slider_list() {
    let helper = env!("CARGO_BIN_EXE_denial-panel-js");
    let state = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    // SAFETY: this integration test binary contains only this test, which sets
    // these variables before spawning any helper process.
    unsafe {
        std::env::set_var("DENIAL_PANEL_JS_HELPER", helper);
        std::env::set_var("XDG_STATE_HOME", state.path());
        std::env::set_var("XDG_CONFIG_HOME", config.path());
    }

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/eq-presets");
    let manifest = read_manifest_file(&root.join("extension.json")).unwrap();
    let mut extension = Extension {
        manifest,
        root,
        source: Source::User,
    };

    let timeout = Duration::from_secs(5);
    let pages = script::describe(&extension, BTreeMap::new(), "en", timeout).unwrap();
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].id, "main");

    let curve = pages[0]
        .sections
        .iter()
        .flat_map(|section| section.items.iter())
        .find(|item| item.id == "eqCurve")
        .expect("curve item");
    match &curve.widget {
        Widget::Curve {
            points,
            rows,
            show_rows,
            default,
            ..
        } => {
            assert_eq!(points.len(), 10);
            assert_eq!(rows.len(), 10);
            assert!(show_rows);
            assert_eq!(default.len(), 10);
            assert_eq!(curve.default_value(), Some(json!(default)));
        }
        _ => panic!("expected curve"),
    }

    let bands = pages[0]
        .sections
        .iter()
        .flat_map(|section| section.items.iter())
        .find(|item| item.id == "eqBands")
        .expect("slider-list item");
    match &bands.widget {
        Widget::SliderList { rows } => {
            assert_eq!(rows.len(), 10);
            let expected = Value::Object(
                rows.iter()
                    .map(|row| (row.id.clone(), json!(row.default)))
                    .collect(),
            );
            assert_eq!(bands.default_value(), Some(expected));
        }
        _ => panic!("expected slider-list"),
    }

    let name = pages[0]
        .sections
        .iter()
        .flat_map(|section| section.items.iter())
        .find(|item| item.id == "profileName")
        .expect("text item");
    assert!(matches!(&name.widget, Widget::Text { max_length: 48, .. }));

    let preset = pages[0]
        .sections
        .iter()
        .flat_map(|section| section.items.iter())
        .find(|item| item.id == "preset")
        .expect("choice item");
    let initial_options = match &preset.widget {
        Widget::Choice { options, .. } => options.len(),
        _ => panic!("expected choice"),
    };
    assert!((2..=6).contains(&initial_options));

    extension.manifest.pages = pages;

    // Drag-style values: a 10-point curve and a 10-row slider-list object.
    let curve_values: Vec<f64> = (0..10).map(|index| index as f64 - 4.0).collect();
    let band_values = json!({
        "b31": -3.0,
        "b62": -2.0,
        "b125": -1.0,
        "b250": 0.0,
        "b500": 1.0,
        "b1k": 2.0,
        "b2k": 1.0,
        "b4k": 0.0,
        "b8k": -1.0,
        "b16k": -2.0
    });
    let mut values = BTreeMap::new();
    values.insert("profileName".to_owned(), json!("My Preset"));
    values.insert("eqCurve".to_owned(), json!(curve_values));
    values.insert("eqBands".to_owned(), band_values.clone());

    // Saving commits the name and makes the new preset appear in the dynamic
    // choice after the panel re-runs describe with the action's values.
    let saved = script::action(&extension, "save", "save", values.clone(), "en", timeout).unwrap();
    assert!(saved.values.is_empty());
    assert!(
        saved
            .message
            .as_deref()
            .is_some_and(|message| message.contains("My Preset"))
    );
    let next = values.clone();
    let pages = script::describe(&extension, next.clone(), "en", timeout).unwrap();
    let preset = pages[0]
        .sections
        .iter()
        .flat_map(|section| section.items.iter())
        .find(|item| item.id == "preset")
        .expect("choice item");
    match &preset.widget {
        Widget::Choice { options, .. } => {
            assert!(options.iter().any(|option| option.value == "My Preset"));
        }
        _ => panic!("expected choice"),
    }
    extension.manifest.pages = pages;

    // Selecting the newly saved preset feeds it back through describe.
    let mut selected = next.clone();
    selected.insert("preset".to_owned(), json!("My Preset"));
    let pages = script::describe(&extension, selected, "en", timeout).unwrap();
    let preset = pages[0]
        .sections
        .iter()
        .flat_map(|section| section.items.iter())
        .find(|item| item.id == "preset")
        .expect("choice item");
    match &preset.widget {
        Widget::Choice { default, .. } => assert_eq!(default, "My Preset"),
        _ => panic!("expected choice"),
    }
    extension.manifest.pages = pages;

    // Values survive a restart: save the store, load it, snapshot it, and feed
    // the snapshot back into describe.
    let store_dir = tempfile::tempdir().unwrap();
    let path = store_dir.path().join("denial-panel/values.json");
    let mut store = Values::default();
    for (id, value) in &next {
        store.set(&extension.manifest.id, id, value.clone());
    }
    store.save_to(&path).unwrap();
    let (loaded, warning) = Values::load_from(&path);
    assert!(warning.is_none());
    let snapshot = loaded.snapshot(&extension.manifest);
    assert_eq!(snapshot["profileName"], json!("My Preset"));
    assert_eq!(snapshot["eqCurve"], json!(curve_values));
    assert_eq!(snapshot["eqBands"], band_values);
    let pages = script::describe(&extension, snapshot, "en", timeout).unwrap();
    assert!(pages[0].sections.iter().any(|section| {
        section.items.iter().any(|item| match &item.widget {
            Widget::Choice { options, .. } if item.id == "preset" => {
                options.iter().any(|option| option.value == "My Preset")
            }
            _ => false,
        })
    }));

    // Out-of-range, wrong-length and non-numeric curve values are rejected by
    // validation instead of crashing, and an empty preset name is an action
    // error rather than a panic.
    let eq_curve = extension.manifest.find_item("eqCurve").unwrap();
    assert_eq!(eq_curve.coerce_value(&json!([0, 0])), None);
    assert_eq!(
        eq_curve.coerce_value(&json!(vec![0.0; 10])),
        Some(json!(vec![0.0; 10]))
    );
    assert_eq!(
        eq_curve.coerce_value(&json!([0, 0, 0, 0, 0, 0, 0, 0, 0, 13])),
        None
    );
    assert_eq!(
        eq_curve.coerce_value(&json!([0, 0, 0, 0, 0, 0, 0, 0, 0, "x"])),
        None
    );
    assert_eq!(eq_curve.coerce_value(&json!({"a": 1})), None);
    let error =
        script::action(&extension, "save", "save", BTreeMap::new(), "en", timeout).unwrap_err();
    assert!(error.contains("preset name"), "{error}");

    let chinese = script::action(&extension, "save", "save", values, "zh-Hans", timeout).unwrap();
    assert!(
        chinese
            .message
            .as_deref()
            .is_some_and(|message| message.contains("已保存预设"))
    );

    // A script returning malformed curve values gets a validation error, not a
    // panic, and valid updates still round-trip.
    let bad_dir = tempfile::tempdir().unwrap();
    std::fs::write(
        bad_dir.path().join("main.js"),
        r#"
const api = globalThis.panel;
api.describe = () => ({
  pages: [{
    id: "main",
    title: "Main",
    sections: [{
      items: [
        {
          id: "eq", type: "curve", title: "EQ",
          min: -12, max: 12, step: 1,
          points: [
            { id: "a", label: "A", x: 100 },
            { id: "b", label: "B", x: 1000 }
          ],
          default: [0, 0]
        },
        { id: "badLen", type: "action", title: "Bad length", handler: "badLen" },
        { id: "badRange", type: "action", title: "Bad range", handler: "badRange" },
        { id: "badType", type: "action", title: "Bad type", handler: "badType" },
        { id: "ok", type: "action", title: "OK", handler: "ok" }
      ]
    }]
  }]
});
api.actions.badLen = () => ({ ok: true, values: { eq: [0] } });
api.actions.badRange = () => ({ ok: true, values: { eq: [0, 99] } });
api.actions.badType = () => ({ ok: true, values: { eq: [0, "x"] } });
api.actions.ok = () => ({ ok: true, values: { eq: [1, 2] } });
"#,
    )
    .unwrap();
    let bad_manifest = parse_manifest(
        &serde_json::to_vec(&json!({
            "schema_version": 1,
            "id": "org.example.bad-curve",
            "name": "Bad curve",
            "script": { "engine": "quickjs", "entry": "main.js" }
        }))
        .unwrap(),
    )
    .unwrap();
    let mut bad_extension = Extension {
        manifest: bad_manifest,
        root: bad_dir.path().to_path_buf(),
        source: Source::User,
    };
    let pages = script::describe(&bad_extension, BTreeMap::new(), "en", timeout).unwrap();
    bad_extension.manifest.pages = pages;
    for handler in ["badLen", "badRange", "badType"] {
        let error = script::action(
            &bad_extension,
            handler,
            handler,
            BTreeMap::new(),
            "en",
            timeout,
        )
        .unwrap_err();
        assert!(error.contains("does not fit item"), "{handler}: {error}");
    }
    let ok = script::action(&bad_extension, "ok", "ok", BTreeMap::new(), "en", timeout).unwrap();
    assert_eq!(ok.values.get("eq"), Some(&json!([1.0, 2.0])));
}
