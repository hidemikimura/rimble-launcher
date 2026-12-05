//! Turns a query into result items for each panel mode.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::apps::AppEntry;
use crate::calc;
use crate::clipboard_history::ClipboardHistory;
use crate::format;
use crate::fuzzy;

/// Most launcher results kept (the panel scrolls through them).
const MAX_LAUNCHER_RESULTS: usize = 50;
const PREVIEW_CHARS: usize = 90;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Open an application bundle.
    Open(PathBuf),
    /// Put text on the clipboard.
    Copy(String),
    /// Put text on the clipboard and paste it into the frontmost app.
    Paste(Arc<str>),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Icon {
    /// The Finder icon of a file.
    File(PathBuf),
    /// An SF Symbol name.
    Symbol(&'static str),
}

/// What the clipboard preview pane shows for an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub text: Arc<str>,
    /// Unix seconds.
    pub copied_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub title: String,
    pub subtitle: String,
    pub icon: Icon,
    pub action: Action,
    pub preview: Option<Preview>,
}

/// Launcher results: an inline calculation (if any) followed by apps ranked
/// by fuzzy score. An empty query yields nothing.
pub fn launcher_items(query: &str, apps: &[AppEntry], home: &Path) -> Vec<Item> {
    let query = query.trim();
    if query.is_empty() {
        return Vec::new();
    }
    let calculation = calc::calculate(query).map(|result| Item {
        title: result.clone(),
        subtitle: format!("{query} の計算結果 — Enter でコピー"),
        icon: Icon::Symbol("equal.circle.fill"),
        action: Action::Copy(result),
        preview: None,
    });
    calculation
        .into_iter()
        .chain(ranked_apps(query, apps).into_iter().map(|app| app_item(app, home)))
        .take(MAX_LAUNCHER_RESULTS)
        .collect()
}

fn ranked_apps<'a>(query: &str, apps: &'a [AppEntry]) -> Vec<&'a AppEntry> {
    let mut scored: Vec<(i64, &AppEntry)> =
        apps.iter().filter_map(|app| app_score(query, app).map(|s| (s, app))).collect();
    scored.sort_by(|(sa, a), (sb, b)| {
        sb.cmp(sa)
            .then_with(|| a.title().chars().count().cmp(&b.title().chars().count()))
            .then_with(|| a.title().cmp(b.title()))
    });
    scored.into_iter().map(|(_, app)| app).collect()
}

fn app_score(query: &str, app: &AppEntry) -> Option<i64> {
    let by_name = fuzzy::score(query, &app.name);
    let by_localized = app.localized_name.as_deref().and_then(|n| fuzzy::score(query, n));
    by_name.max(by_localized)
}

fn app_item(app: &AppEntry, home: &Path) -> Item {
    Item {
        title: app.title().to_string(),
        subtitle: format::tilde_path(&app.path, home),
        icon: Icon::File(app.path.clone()),
        action: Action::Open(app.path.clone()),
        preview: None,
    }
}

/// Clipboard results filtered by `query`, most recent first.
pub fn clipboard_items(query: &str, history: &ClipboardHistory, now: u64) -> Vec<Item> {
    history
        .search(query)
        .into_iter()
        .map(|entry| Item {
            title: format::preview_line(&entry.text, PREVIEW_CHARS),
            subtitle: format::clip_details(&entry.text, entry.copied_at, now),
            icon: Icon::Symbol("doc.on.clipboard"),
            action: Action::Paste(Arc::clone(&entry.text)),
            preview: Some(Preview { text: Arc::clone(&entry.text), copied_at: entry.copied_at }),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, localized: Option<&str>) -> AppEntry {
        AppEntry {
            name: name.into(),
            localized_name: localized.map(str::to_string),
            path: PathBuf::from(format!("/Applications/{name}.app")),
        }
    }

    fn titles(items: &[Item]) -> Vec<&str> {
        items.iter().map(|i| i.title.as_str()).collect()
    }

    #[test]
    fn empty_query_returns_nothing() {
        assert!(launcher_items("  ", &[app("Safari", None)], Path::new("/Users/me")).is_empty());
    }

    #[test]
    fn calculation_comes_first_and_copies_result() {
        let items = launcher_items("1+5", &[app("1Password", None)], Path::new("/Users/me"));
        assert_eq!(items[0].title, "6");
        assert_eq!(items[0].action, Action::Copy("6".into()));
    }

    #[test]
    fn apps_are_ranked_by_score() {
        let apps = [app("Notes Archive", None), app("Notes", None), app("Keynote", None)];
        let items = launcher_items("note", &apps, Path::new("/Users/me"));
        assert_eq!(titles(&items), vec!["Notes", "Notes Archive", "Keynote"]);
        assert_eq!(items[0].action, Action::Open(PathBuf::from("/Applications/Notes.app")));
    }

    #[test]
    fn localized_name_is_searchable_and_shown() {
        let apps = [app("System Settings", Some("システム設定"))];
        let by_english = launcher_items("settings", &apps, Path::new("/Users/me"));
        let by_japanese = launcher_items("設定", &apps, Path::new("/Users/me"));
        assert_eq!(titles(&by_english), vec!["システム設定"]);
        assert_eq!(titles(&by_japanese), vec!["システム設定"]);
    }

    #[test]
    fn clipboard_items_paste_full_text_with_preview_title() {
        let history = ClipboardHistory::new(10).with_copied("first line\nsecond line", 0).unwrap();
        let items = clipboard_items("", &history, 60);
        assert_eq!(items[0].title, "first line");
        assert_eq!(items[0].subtitle, "22文字 · 2行 · 1分前");
        assert_eq!(items[0].action, Action::Paste(Arc::from("first line\nsecond line")));
    }

    #[test]
    fn clipboard_items_carry_full_text_for_the_preview() {
        let history = ClipboardHistory::new(10).with_copied("full\ntext", 42).unwrap();
        let items = clipboard_items("", &history, 60);
        assert_eq!(items[0].preview, Some(Preview { text: Arc::from("full\ntext"), copied_at: 42 }));
    }

    #[test]
    fn launcher_items_have_no_preview() {
        let items = launcher_items("1+5", &[app("Safari", None)], Path::new("/Users/me"));
        assert!(items.iter().all(|item| item.preview.is_none()));
    }

    #[test]
    fn clipboard_items_are_filtered() {
        let history =
            ClipboardHistory::new(10).with_copied("apple", 0).unwrap().with_copied("banana", 0).unwrap();
        assert_eq!(titles(&clipboard_items("app", &history, 0)), vec!["apple"]);
    }
}
