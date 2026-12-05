//! Clipboard history: an immutable, size-limited, most-recent-first list.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// Entries larger than this are not recorded (keeps memory and disk small).
pub const MAX_ENTRY_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipEntry {
    /// Shared so that copying the history is cheap.
    pub text: Arc<str>,
    /// Unix time (seconds) of the most recent copy.
    pub copied_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardHistory {
    entries: Vec<ClipEntry>,
    limit: usize,
    /// Entries older than this many seconds are dropped; `None` keeps them forever.
    max_age_secs: Option<u64>,
}

impl ClipboardHistory {
    pub fn new(limit: usize) -> Self {
        Self { entries: Vec::new(), limit, max_age_secs: None }
    }

    /// Restores a history from saved entries, keeping at most `limit`.
    pub fn from_entries(entries: Vec<ClipEntry>, limit: usize) -> Self {
        Self { entries: entries.into_iter().take(limit).collect(), limit, max_age_secs: None }
    }

    /// Returns a copy that expires entries older than `max_age_secs`.
    pub fn with_max_age(&self, max_age_secs: Option<u64>) -> Self {
        Self { max_age_secs, ..self.clone() }
    }

    /// Returns a copy keeping at most `limit` entries from now on.
    pub fn with_limit(&self, limit: usize) -> Self {
        Self { entries: self.entries.iter().take(limit).cloned().collect(), limit, ..self.clone() }
    }

    /// Returns an empty copy with the same limit and retention.
    pub fn cleared(&self) -> Self {
        Self { entries: Vec::new(), ..self.clone() }
    }

    /// Returns a copy without expired entries, or `None` if none expired.
    pub fn pruned(&self, now: u64) -> Option<Self> {
        let max_age = self.max_age_secs?;
        let cutoff = now.saturating_sub(max_age);
        let kept: Vec<ClipEntry> = self.entries.iter().filter(|e| e.copied_at >= cutoff).cloned().collect();
        (kept.len() != self.entries.len()).then(|| Self { entries: kept, ..self.clone() })
    }

    pub fn entries(&self) -> &[ClipEntry] {
        &self.entries
    }

    /// Whether `text` is worth recording at all.
    pub fn accepts(text: &str) -> bool {
        !text.trim().is_empty() && text.len() <= MAX_ENTRY_BYTES
    }

    /// Returns a new history with `text` at the front. An identical earlier
    /// entry is moved rather than duplicated. Returns `None` when nothing
    /// would change (rejected text, or `text` is already the newest entry).
    pub fn with_copied(&self, text: &str, now: u64) -> Option<Self> {
        if !Self::accepts(text) {
            return None;
        }
        if self.entries.first().is_some_and(|e| &*e.text == text) {
            return None;
        }
        let newest = ClipEntry { text: Arc::from(text), copied_at: now };
        let entries = std::iter::once(newest)
            .chain(self.entries.iter().filter(|e| &*e.text != text).cloned())
            .take(self.limit)
            .collect();
        Some(Self { entries, ..self.clone() })
    }

    /// Entries containing every whitespace-separated term of `query`
    /// (case-insensitive), most recent first. An empty query returns all.
    pub fn search(&self, query: &str) -> Vec<&ClipEntry> {
        let terms: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        self.entries
            .iter()
            .filter(|entry| {
                let haystack = entry.text.to_lowercase();
                terms.iter().all(|term| haystack.contains(term.as_str()))
            })
            .collect()
    }
}

/// Reads saved entries. A missing file is an empty history.
pub fn load_entries(path: &Path) -> io::Result<Vec<ClipEntry>> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::other),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// Writes entries atomically (temp file + rename), readable only by the user.
pub fn save_entries(path: &Path, entries: &[ClipEntry]) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec(entries).map_err(io::Error::other)?)?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    fn texts(history: &ClipboardHistory) -> Vec<&str> {
        history.entries().iter().map(|e| &*e.text).collect()
    }

    #[test]
    fn newest_copy_goes_first() {
        let history = ClipboardHistory::new(10).with_copied("a", 1).unwrap().with_copied("b", 2).unwrap();
        assert_eq!(texts(&history), vec!["b", "a"]);
    }

    #[test]
    fn copying_existing_text_moves_it_to_front_without_duplicates() {
        let history = ClipboardHistory::new(10)
            .with_copied("a", 1)
            .unwrap()
            .with_copied("b", 2)
            .unwrap()
            .with_copied("a", 3)
            .unwrap();
        assert_eq!(texts(&history), vec!["a", "b"]);
        assert_eq!(history.entries()[0].copied_at, 3);
    }

    #[test]
    fn original_history_is_not_modified() {
        let original = ClipboardHistory::new(10).with_copied("a", 1).unwrap();
        let _updated = original.with_copied("b", 2).unwrap();
        assert_eq!(texts(&original), vec!["a"]);
    }

    #[test]
    fn repeated_newest_copy_is_a_no_op() {
        let history = ClipboardHistory::new(10).with_copied("a", 1).unwrap();
        assert_eq!(history.with_copied("a", 2), None);
    }

    #[test]
    fn limit_drops_oldest() {
        let history = ClipboardHistory::new(2)
            .with_copied("a", 1)
            .unwrap()
            .with_copied("b", 2)
            .unwrap()
            .with_copied("c", 3)
            .unwrap();
        assert_eq!(texts(&history), vec!["c", "b"]);
    }

    #[test]
    fn rejects_blank_and_oversized_text() {
        let history = ClipboardHistory::new(10);
        assert_eq!(history.with_copied("  \n", 1), None);
        assert_eq!(history.with_copied(&"x".repeat(MAX_ENTRY_BYTES + 1), 1), None);
    }

    #[test]
    fn search_matches_all_terms_case_insensitively() {
        let history = ClipboardHistory::new(10)
            .with_copied("Hello World", 1)
            .unwrap()
            .with_copied("hello there", 2)
            .unwrap()
            .with_copied("こんにちは世界", 3)
            .unwrap();
        let found: Vec<&str> = history.search("HELLO world").iter().map(|e| &*e.text).collect();
        assert_eq!(found, vec!["Hello World"]);
        assert_eq!(history.search("世界").len(), 1);
        assert_eq!(history.search("").len(), 3);
    }

    #[test]
    fn from_entries_respects_limit() {
        let entries = (0..5).map(|i| ClipEntry { text: Arc::from(i.to_string()), copied_at: i }).collect();
        assert_eq!(ClipboardHistory::from_entries(entries, 3).entries().len(), 3);
    }

    #[test]
    fn pruned_drops_entries_older_than_max_age() {
        let history = ClipboardHistory::new(10)
            .with_copied("old", 100)
            .unwrap()
            .with_copied("new", 1_000)
            .unwrap()
            .with_max_age(Some(500));
        let pruned = history.pruned(1_200).unwrap();
        assert_eq!(texts(&pruned), vec!["new"]);
        assert_eq!(pruned.pruned(1_200), None);
    }

    #[test]
    fn with_limit_truncates_and_applies_to_future_copies() {
        let history = ClipboardHistory::new(10)
            .with_copied("a", 1)
            .unwrap()
            .with_copied("b", 2)
            .unwrap()
            .with_copied("c", 3)
            .unwrap()
            .with_limit(2);
        assert_eq!(texts(&history), vec!["c", "b"]);
        assert_eq!(texts(&history.with_copied("d", 4).unwrap()), vec!["d", "c"]);
    }

    #[test]
    fn cleared_keeps_policy() {
        let history = ClipboardHistory::new(1).with_copied("a", 1).unwrap().cleared();
        assert!(history.entries().is_empty());
        assert_eq!(texts(&history.with_copied("b", 2).unwrap().with_copied("c", 3).unwrap()), vec!["c"]);
    }

    #[test]
    fn pruned_without_max_age_keeps_everything() {
        let history = ClipboardHistory::new(10).with_copied("old", 0).unwrap();
        assert_eq!(history.pruned(u64::MAX), None);
    }

    #[test]
    fn save_then_load_round_trips_with_private_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDir::new("history");
        let path = dir.path().join("history.json");
        let history = ClipboardHistory::new(10).with_copied("秘密", 7).unwrap();

        save_entries(&path, history.entries()).unwrap();

        assert_eq!(load_entries(&path).unwrap(), history.entries());
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn loading_missing_file_gives_empty_history() {
        let dir = TempDir::new("history-missing");
        assert!(load_entries(&dir.path().join("nope.json")).unwrap().is_empty());
    }

    #[test]
    fn loading_corrupt_file_is_an_error() {
        let dir = TempDir::new("history-corrupt");
        dir.write("history.json", "{not json");
        assert!(load_entries(&dir.path().join("history.json")).is_err());
    }
}
