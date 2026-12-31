//! Finding installed extensions.
//!
//! Extensions live under `denial-panel/extensions/<directory>/extension.json`
//! in `$XDG_DATA_HOME` and each entry of `$XDG_DATA_DIRS`. Directories are
//! searched in that order and the first manifest for an extension id wins, so
//! a user-installed copy shadows a system package's copy. A broken manifest
//! is reported and skipped; it never stops the other extensions from loading.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

use super::manifest::{MANIFEST_FILE, MAX_MANIFEST_BYTES, Manifest, parse_manifest};
use super::paths;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    User,
    System,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Extension {
    pub manifest: Manifest,
    /// The extension's own directory, the base for `{extension_dir}`.
    pub root: PathBuf,
    pub source: Source,
}

#[derive(Clone, Debug, Default)]
pub struct Discovery {
    pub extensions: Vec<Extension>,
    pub warnings: Vec<String>,
}

/// Reads `path` as an extension manifest, refusing files above the size
/// limit before allocating them.
pub fn read_manifest_file(path: &Path) -> Result<Manifest, String> {
    let mut file = std::fs::File::open(path)
        .map_err(|error| format!("could not open {}: {error}", path.display()))?;
    if let Ok(metadata) = file.metadata()
        && metadata.len() > MAX_MANIFEST_BYTES as u64
    {
        return Err(format!(
            "{} is larger than {MAX_MANIFEST_BYTES} bytes",
            path.display()
        ));
    }
    let mut bytes = Vec::new();
    file.by_ref()
        .take(MAX_MANIFEST_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err(format!(
            "{} is larger than {MAX_MANIFEST_BYTES} bytes",
            path.display()
        ));
    }
    parse_manifest(&bytes)
}

/// Finds extensions in `data_home/denial-panel/extensions` and in each
/// `data_dirs` entry's `denial-panel/extensions`, user first.
pub fn discover(data_home: &Path, data_dirs: &[PathBuf]) -> Discovery {
    let mut roots = Vec::with_capacity(1 + data_dirs.len());
    roots.push(paths::extensions_dir(data_home));
    roots.extend(data_dirs.iter().map(|dir| paths::extensions_dir(dir)));

    let mut discovery = Discovery::default();
    let mut seen = HashSet::new();
    for (root_ix, root) in roots.iter().enumerate() {
        let source = if root_ix == 0 {
            Source::User
        } else {
            Source::System
        };
        let entries = match std::fs::read_dir(root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                discovery
                    .warnings
                    .push(format!("could not read {}: {error}", root.display()));
                continue;
            }
        };
        let mut dirs: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| !name.starts_with('.'))
            })
            .filter(|path| path.is_dir())
            .collect();
        dirs.sort();
        for dir in dirs {
            let manifest_path = dir.join(MANIFEST_FILE);
            if !manifest_path.is_file() {
                discovery.warnings.push(format!(
                    "{} has no {MANIFEST_FILE}; skipping",
                    dir.display()
                ));
                continue;
            }
            match read_manifest_file(&manifest_path) {
                Ok(manifest) => {
                    if !seen.insert(manifest.id.clone()) {
                        log::info!(
                            "panel: extension {} at {} is shadowed",
                            manifest.id,
                            dir.display()
                        );
                        continue;
                    }
                    discovery.extensions.push(Extension {
                        manifest,
                        root: dir,
                        source,
                    });
                }
                Err(error) => discovery
                    .warnings
                    .push(format!("{}: {error}", manifest_path.display())),
            }
        }
    }
    let language = denial_look::words::language();
    discovery.extensions.sort_by(|a, b| {
        a.manifest
            .name
            .resolve(language)
            .to_lowercase()
            .cmp(&b.manifest.name.resolve(language).to_lowercase())
            .then_with(|| a.manifest.id.cmp(&b.manifest.id))
    });
    discovery
}

/// Finds extensions in the current session's XDG data directories.
pub fn discover_current() -> Discovery {
    discover(&paths::data_home(), &paths::data_dirs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(id: &str, name: &str) -> String {
        serde_json::json!({
            "schema_version": 1,
            "id": id,
            "name": name,
            "pages": [{
                "id": "main",
                "title": "Main",
                "sections": [{ "items": [
                    { "id": "x", "type": "info", "title": "X", "value": "1" }
                ] }]
            }]
        })
        .to_string()
    }

    fn install(root: &Path, dir: &str, id: &str, name: &str) {
        let path = root.join("denial-panel/extensions").join(dir);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("extension.json"), manifest(id, name)).unwrap();
    }

    #[test]
    fn discovers_user_and_system_with_user_shadowing() {
        let user = tempfile::tempdir().unwrap();
        let system = tempfile::tempdir().unwrap();
        install(user.path(), "a", "org.example.a", "Alpha User");
        install(system.path(), "a", "org.example.a", "Alpha System");
        install(system.path(), "b", "org.example.b", "Beta");
        let found = discover(user.path(), &[system.path().to_path_buf()]);
        assert!(found.warnings.is_empty(), "{:?}", found.warnings);
        let ids: Vec<&str> = found
            .extensions
            .iter()
            .map(|e| e.manifest.id.as_str())
            .collect();
        assert_eq!(ids, vec!["org.example.a", "org.example.b"]);
        let a = &found.extensions[0];
        assert_eq!(
            a.manifest
                .name
                .resolve(denial_look::words::Language::English),
            "Alpha User"
        );
        assert_eq!(a.source, Source::User);
        assert_eq!(found.extensions[1].source, Source::System);
    }

    #[test]
    fn reports_broken_manifests_and_skips_them() {
        let user = tempfile::tempdir().unwrap();
        let bad = user.path().join("denial-panel/extensions/bad");
        std::fs::create_dir_all(&bad).unwrap();
        std::fs::write(bad.join("extension.json"), b"{ nope").unwrap();
        let found = discover(user.path(), &[]);
        assert!(found.extensions.is_empty());
        assert_eq!(found.warnings.len(), 1);
    }
}
