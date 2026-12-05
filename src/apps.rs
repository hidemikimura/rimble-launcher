//! Discovery of installed application bundles.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// How deep to look inside each search directory (so that e.g.
/// `/Applications/Utilities/*.app` is found). `.app` bundles are never entered.
const MAX_SCAN_DEPTH: usize = 2;
const APP_EXTENSION: &str = "app";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    /// Bundle file name without `.app`, e.g. `System Settings`.
    pub name: String,
    /// Localized display name when it differs from `name`, e.g. `システム設定`.
    pub localized_name: Option<String>,
    pub path: PathBuf,
}

impl AppEntry {
    pub fn title(&self) -> &str {
        self.localized_name.as_deref().unwrap_or(&self.name)
    }
}

/// Standard locations scanned for applications.
pub fn default_search_roots(home: &Path) -> Vec<PathBuf> {
    vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
        PathBuf::from("/System/Library/CoreServices/Finder.app"),
        PathBuf::from("/System/Library/CoreServices/Applications"),
        home.join("Applications"),
    ]
}

/// Builds the app index from `roots`. A root may itself be an `.app` bundle.
/// `display_name` supplies the localized name for a bundle path.
pub fn build_index(roots: &[PathBuf], display_name: impl Fn(&Path) -> Option<String>) -> Vec<AppEntry> {
    let mut seen = HashSet::new();
    roots
        .iter()
        .flat_map(|root| find_bundles(root, MAX_SCAN_DEPTH))
        .filter(|path| seen.insert(fs::canonicalize(path).unwrap_or_else(|_| path.clone())))
        .filter_map(|path| entry_for(path, &display_name))
        .collect()
}

fn entry_for(path: PathBuf, display_name: &impl Fn(&Path) -> Option<String>) -> Option<AppEntry> {
    let name = path.file_stem()?.to_str()?.to_string();
    let localized_name = display_name(&path)
        .map(|n| n.strip_suffix(".app").map(str::to_string).unwrap_or(n))
        .filter(|n| !n.is_empty() && *n != name);
    Some(AppEntry { name, localized_name, path })
}

fn is_app_bundle(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == APP_EXTENSION)
}

fn is_hidden(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.'))
}

fn find_bundles(root: &Path, depth: usize) -> Vec<PathBuf> {
    if is_app_bundle(root) {
        return if root.is_dir() { vec![root.to_path_buf()] } else { Vec::new() };
    }
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = Vec::new();
    for path in entries.flatten().map(|e| e.path()) {
        if is_hidden(&path) || !path.is_dir() {
            continue;
        }
        if is_app_bundle(&path) {
            found.push(path);
        } else if depth > 1 {
            found.extend(find_bundles(&path, depth - 1));
        }
    }
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn finds_bundles_in_root_and_one_level_down() {
        let dir = TempDir::new("apps-scan");
        dir.mkdir("Safari.app/Contents");
        dir.mkdir("Utilities/Terminal.app");
        dir.mkdir("Deep/Nested/Hidden.app");
        dir.mkdir(".Secret.app");
        dir.write("notes.txt", "");

        let index = build_index(&[dir.path().to_path_buf()], |_| None);
        let names: Vec<&str> = index.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, vec!["Safari", "Terminal"]);
    }

    #[test]
    fn does_not_descend_into_bundles() {
        let dir = TempDir::new("apps-nested");
        dir.mkdir("Outer.app/Contents/Helpers/Inner.app");
        let index = build_index(&[dir.path().to_path_buf()], |_| None);
        assert_eq!(index.len(), 1);
        assert_eq!(index[0].name, "Outer");
    }

    #[test]
    fn accepts_bundle_as_root_and_deduplicates() {
        let dir = TempDir::new("apps-root");
        dir.mkdir("Finder.app");
        let bundle = dir.path().join("Finder.app");
        let index = build_index(&[bundle.clone(), dir.path().to_path_buf()], |_| None);
        assert_eq!(index.len(), 1);
    }

    #[test]
    fn keeps_localized_name_only_when_different() {
        let dir = TempDir::new("apps-l10n");
        dir.mkdir("System Settings.app");
        dir.mkdir("Safari.app");
        let index = build_index(&[dir.path().to_path_buf()], |p| {
            let stem = p.file_stem()?.to_str()?;
            Some(if stem == "System Settings" { "システム設定.app".into() } else { stem.into() })
        });
        let safari = index.iter().find(|a| a.name == "Safari").unwrap();
        let settings = index.iter().find(|a| a.name == "System Settings").unwrap();
        assert_eq!(safari.localized_name, None);
        assert_eq!(settings.localized_name.as_deref(), Some("システム設定"));
        assert_eq!(settings.title(), "システム設定");
    }

    #[test]
    fn missing_root_yields_nothing() {
        let index = build_index(&[PathBuf::from("/definitely/not/here")], |_| None);
        assert!(index.is_empty());
    }
}
