//! Widget values the user changed, kept in
//! `$XDG_CONFIG_HOME/denial-panel/values.json`.
//!
//! Only changed values are stored; an item that was never touched keeps the
//! default from its manifest. Values are keyed by extension id and item id,
//! so an extension's data can be reinstalled or upgraded without losing the
//! user's choices. Values of extensions that are not installed are kept.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::manifest::{Item, Manifest};

pub const VALUES_VERSION: u32 = 1;
pub const MAX_VALUES_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values {
    pub extensions: BTreeMap<String, BTreeMap<String, Value>>,
}

#[derive(Serialize, Deserialize)]
struct File {
    version: u32,
    #[serde(default)]
    values: BTreeMap<String, BTreeMap<String, Value>>,
}

impl Values {
    /// Reads the values file; a missing file is an empty store, a bad or
    /// oversized one is reported and replaced in memory by an empty store.
    pub fn load_from(path: &Path) -> (Self, Option<String>) {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return (Self::default(), None);
            }
            Err(error) => {
                return (
                    Self::default(),
                    Some(format!("could not read {}: {error}", path.display())),
                );
            }
        };
        if bytes.len() > MAX_VALUES_BYTES {
            return (
                Self::default(),
                Some(format!(
                    "{} is larger than {MAX_VALUES_BYTES} bytes; using defaults",
                    path.display()
                )),
            );
        }
        match serde_json::from_slice::<File>(&bytes) {
            Ok(file) if file.version == VALUES_VERSION => (
                Self {
                    extensions: file.values,
                },
                None,
            ),
            Ok(file) => (
                Self::default(),
                Some(format!(
                    "{} has values version {} (expected {VALUES_VERSION}); using defaults",
                    path.display(),
                    file.version
                )),
            ),
            Err(error) => (
                Self::default(),
                Some(format!(
                    "{} is not valid values JSON ({error}); using defaults",
                    path.display()
                )),
            ),
        }
    }

    pub fn load() -> (Self, Option<String>) {
        Self::load_from(&super::paths::values_path())
    }

    /// The current value of `item` in extension `extension_id`: the stored
    /// value when it still fits the manifest, else the manifest default.
    pub fn get(&self, extension_id: &str, item: &Item) -> Option<Value> {
        let default = item.default_value()?;
        let stored = self
            .extensions
            .get(extension_id)
            .and_then(|items| items.get(&item.id))
            .and_then(|value| item.coerce_value(value));
        Some(stored.unwrap_or(default))
    }

    /// Sets an item's value in memory.
    pub fn set(&mut self, extension_id: &str, item_id: &str, value: Value) {
        self.extensions
            .entry(extension_id.to_owned())
            .or_default()
            .insert(item_id.to_owned(), value);
    }

    /// Writes the store atomically beside `path`, mode 0600.
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let file = File {
            version: VALUES_VERSION,
            values: self.extensions.clone(),
        };
        let text = serde_json::to_vec_pretty(&file)
            .map_err(|error| format!("could not encode values: {error}"))?;
        let parent = path
            .parent()
            .ok_or_else(|| format!("{} has no parent directory", path.display()))?;
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
        let temporary = parent.join(format!(
            ".values-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or_default()
        ));
        let written = (|| -> std::io::Result<()> {
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true).mode(0o600);
            use std::os::unix::fs::OpenOptionsExt;
            let mut file = options.open(&temporary)?;
            file.write_all(&text)?;
            file.sync_all()?;
            std::fs::rename(&temporary, path)
        })();
        if let Err(error) = written {
            let _ = std::fs::remove_file(&temporary);
            return Err(format!("could not save {}: {error}", path.display()));
        }
        Ok(())
    }

    /// Every current value for `manifest`, including defaults, as strings
    /// keyed by item id. Used for diagnostics and tests.
    pub fn snapshot(&self, manifest: &Manifest) -> BTreeMap<String, Value> {
        manifest
            .items()
            .filter_map(|item| {
                self.get(&manifest.id, item)
                    .map(|value| (item.id.clone(), value))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::manifest::parse_manifest;

    fn manifest() -> Manifest {
        let value = serde_json::json!({
            "schema_version": 1,
            "id": "org.example.test",
            "name": "Test",
            "pages": [{
                "id": "main",
                "title": "Main",
                "sections": [{
                    "items": [
                        { "id": "on", "type": "toggle", "title": "On", "default": true },
                        { "id": "mode", "type": "choice", "title": "Mode", "default": "a",
                          "options": [{"value": "a", "label": "A"}, {"value": "b", "label": "B"}] },
                        { "id": "level", "type": "slider", "title": "Level", "min": 0, "max": 10, "default": 4 }
                    ]
                }]
            }]
        });
        parse_manifest(&serde_json::to_vec(&value).unwrap()).unwrap()
    }

    #[test]
    fn defaults_and_validation() {
        let manifest = manifest();
        let mut values = Values::default();
        let on = manifest.find_item("on").unwrap();
        let mode = manifest.find_item("mode").unwrap();
        let level = manifest.find_item("level").unwrap();
        assert_eq!(values.get(&manifest.id, on), Some(Value::Bool(true)));
        values.set(&manifest.id, "mode", Value::from("b"));
        assert_eq!(values.get(&manifest.id, mode), Some(Value::from("b")));
        values.set(&manifest.id, "mode", Value::from("nope"));
        assert_eq!(values.get(&manifest.id, mode), Some(Value::from("a")));
        values.set(&manifest.id, "level", Value::from(99.0));
        assert_eq!(values.get(&manifest.id, level), Some(Value::from(4.0)));
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("denial-panel/values.json");
        let mut values = Values::default();
        values.set("org.example.test", "on", Value::Bool(false));
        values.save_to(&path).unwrap();
        let (loaded, warning) = Values::load_from(&path);
        assert!(warning.is_none());
        assert_eq!(loaded, values);
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn corrupt_file_is_reported_not_overwritten_until_saved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("values.json");
        std::fs::write(&path, b"not json").unwrap();
        let (values, warning) = Values::load_from(&path);
        assert!(values.extensions.is_empty());
        assert!(warning.is_some());
        assert_eq!(std::fs::read(&path).unwrap(), b"not json");
    }

    #[test]
    fn new_widget_defaults_are_in_snapshot_and_roundtrip() {
        let value = serde_json::json!({
            "schema_version": 1,
            "id": "org.example.advanced",
            "name": "Advanced",
            "pages": [{
                "id": "main",
                "title": "Main",
                "sections": [{
                    "items": [
                        {
                            "id": "eq",
                            "type": "curve",
                            "title": "EQ",
                            "min": -12,
                            "max": 12,
                            "step": 1,
                            "points": [
                                { "id": "low", "label": "Low", "x": 100 },
                                { "id": "high", "label": "High", "x": 1000 }
                            ],
                            "default": [0, 0]
                        },
                        {
                            "id": "bands",
                            "type": "slider-list",
                            "title": "Bands",
                            "rows": [
                                { "id": "a", "title": "A", "min": 0, "max": 10, "default": 4 },
                                { "id": "b", "title": "B", "min": 0, "max": 10, "default": 6 }
                            ]
                        },
                        {
                            "id": "name",
                            "type": "text",
                            "title": "Name",
                            "maxLength": 8,
                            "default": "flat"
                        }
                    ]
                }]
            }]
        });
        let manifest = parse_manifest(&serde_json::to_vec(&value).unwrap()).unwrap();
        let mut values = Values::default();
        let snapshot = values.snapshot(&manifest);
        assert_eq!(snapshot["eq"], serde_json::json!([0.0, 0.0]));
        assert_eq!(snapshot["bands"], serde_json::json!({"a": 4.0, "b": 6.0}));
        assert_eq!(snapshot["name"], Value::from("flat"));

        values.set(&manifest.id, "eq", serde_json::json!([3, -4]));
        values.set(&manifest.id, "bands", serde_json::json!({"a": 8, "b": 2}));
        values.set(&manifest.id, "name", Value::from("warm"));
        let snapshot = values.snapshot(&manifest);
        assert_eq!(snapshot["eq"], serde_json::json!([3.0, -4.0]));
        assert_eq!(snapshot["bands"], serde_json::json!({"a": 8.0, "b": 2.0}));
        assert_eq!(snapshot["name"], Value::from("warm"));

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("denial-panel/values.json");
        values.save_to(&path).unwrap();
        let (mut loaded, warning) = Values::load_from(&path);
        assert!(warning.is_none());
        assert_eq!(loaded.snapshot(&manifest), snapshot);

        // Corrupt or out-of-range values fall back to the widget defaults.
        loaded.set(&manifest.id, "eq", serde_json::json!([0]));
        loaded.set(&manifest.id, "bands", serde_json::json!({"a": 99}));
        loaded.set(&manifest.id, "name", Value::from("x".repeat(20)));
        let snapshot = loaded.snapshot(&manifest);
        assert_eq!(snapshot["eq"], serde_json::json!([0.0, 0.0]));
        assert_eq!(snapshot["bands"], serde_json::json!({"a": 4.0, "b": 6.0}));
        assert_eq!(snapshot["name"], Value::from("xxxxxxxx"));
    }
}
