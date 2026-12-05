//! Application state and behaviour: which list is shown, what is selected,
//! and what happens on Enter. All methods run on the main thread.
//!
//! Re-entrancy rule: never hold a `RefCell` borrow while calling AppKit
//! methods that can call back into the delegate (showing/hiding the panel).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{NSImage, NSWorkspace};
use objc2_foundation::{NSString, NSTimer, NSURL};

use super::app_index::AppIndex;
use super::delegate::EventDelegate;
use super::icons::IconCache;
use super::keystroke;
use super::panel::{PanelUi, RowModel};
use super::pasteboard;
use super::preview::PreviewModel;
use super::update_controller::UpdateController;
use crate::clipboard_history::ClipboardHistory;
use crate::config::Config;
use crate::format;
use crate::history_writer::HistoryWriter;
use crate::paths::Paths;
use crate::search::{self, Action, Item};
use crate::selection::Selection;

const CLIPBOARD_POLL_INTERVAL: Duration = Duration::from_millis(400);
/// Delay between hiding the panel and sending ⌘V, so focus has settled.
const PASTE_DELAY: Duration = Duration::from_millis(60);
const LAUNCHER_PLACEHOLDER: &str = "Rimble Search — アプリ名や計算式を入力";
const CLIPBOARD_PLACEHOLDER: &str = "クリップボード履歴を検索";
/// The preview pane shows at most this much of an entry (entries can be 256 KB).
const PREVIEW_MAX_CHARS: usize = 3_000;
const PREVIEW_MAX_LINES: usize = 80;
const EMPTY_HISTORY_MESSAGE: &str = "コピーしたテキストがここに表示されます。";
const NO_MATCH_MESSAGE: &str = "一致する履歴がありません。";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Launcher,
    Clipboard,
}

/// Keyboard commands from the search field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Up,
    Down,
    Execute,
    Cancel,
}

impl Command {
    pub fn from_selector(selector: Sel) -> Option<Self> {
        [
            (sel!(moveUp:), Self::Up),
            (sel!(moveDown:), Self::Down),
            (sel!(insertNewline:), Self::Execute),
            (sel!(cancelOperation:), Self::Cancel),
        ]
        .into_iter()
        .find(|(s, _)| *s == selector)
        .map(|(_, command)| command)
    }
}

struct State {
    mode: Mode,
    items: Vec<Item>,
    selection: Selection,
    history: ClipboardHistory,
    last_change_count: isize,
    rendered_app_generation: u64,
}

pub struct Controller {
    mtm: MainThreadMarker,
    paths: Paths,
    ui: PanelUi,
    delegate: Retained<EventDelegate>,
    state: RefCell<State>,
    apps: AppIndex,
    icons: IconCache,
    writer: HistoryWriter,
    updates: Rc<UpdateController>,
}

impl Controller {
    pub fn new(
        mtm: MainThreadMarker,
        paths: Paths,
        history: ClipboardHistory,
        writer: HistoryWriter,
        config: &Config,
    ) -> Rc<Self> {
        let apps = AppIndex::new(paths.home(), config.expanded_search_paths(paths.home()));
        let visible_rows = config.visible_rows;
        apps.refresh_if_stale();
        Rc::new_cyclic(|weak| {
            let delegate = EventDelegate::new(mtm, weak.clone());
            let ui = PanelUi::new(mtm, &delegate, visible_rows);
            let state = State {
                mode: Mode::Launcher,
                items: Vec::new(),
                selection: Selection::default(),
                history,
                last_change_count: pasteboard::change_count(),
                rendered_app_generation: 0,
            };
            Self {
                mtm,
                paths,
                ui,
                delegate,
                state: RefCell::new(state),
                apps,
                icons: IconCache::default(),
                writer,
                updates: UpdateController::new(mtm, config.check_for_updates),
            }
        })
    }

    pub fn delegate(&self) -> &EventDelegate {
        &self.delegate
    }

    pub fn updates(&self) -> &Rc<UpdateController> {
        &self.updates
    }

    /// Shows the panel in `mode`, or hides it if it is already showing that mode.
    pub fn toggle(&self, mode: Mode) {
        let current = self.state.borrow().mode;
        if self.ui.is_visible() && current == mode {
            self.hide();
            return;
        }
        if mode == Mode::Launcher {
            self.apps.refresh_if_stale();
        }
        self.state.borrow_mut().mode = mode;
        self.ui.reset_query(match mode {
            Mode::Launcher => LAUNCHER_PLACEHOLDER,
            Mode::Clipboard => CLIPBOARD_PLACEHOLDER,
        });
        self.refresh_items();
        self.ui.show(self.mtm);
    }

    pub fn hide(&self) {
        if self.ui.is_visible() {
            self.ui.hide();
        }
    }

    pub fn on_query_changed(&self) {
        self.refresh_items();
    }

    pub fn on_command(&self, command: Command) {
        match command {
            Command::Up => self.move_selection(-1),
            Command::Down => self.move_selection(1),
            Command::Execute => self.execute_selected(),
            Command::Cancel => self.hide(),
        }
    }

    pub fn open_config(&self) {
        let path = NSString::from_str(&self.paths.config_file().to_string_lossy());
        NSWorkspace::sharedWorkspace().openURL(&NSURL::fileURLWithPath(&path));
    }

    /// Applies changed settings immediately (hotkeys are handled elsewhere).
    pub fn apply_config(&self, config: &Config) {
        self.hide();
        self.updates.set_auto_check(config.check_for_updates);
        self.ui.set_visible_rows(self.mtm, config.visible_rows);
        self.apps.set_extra_roots(config.expanded_search_paths(self.paths.home()));
        let mut state = self.state.borrow_mut();
        let updated = state
            .history
            .with_limit(config.clipboard_history_limit)
            .with_max_age(config.clipboard_max_age_secs());
        let updated = updated.pruned(unix_now()).unwrap_or(updated);
        if updated.entries() != state.history.entries() {
            self.writer.save(updated.entries());
        }
        state.history = updated;
    }

    /// Number of clipboard entries currently kept.
    pub fn history_len(&self) -> usize {
        self.state.borrow().history.entries().len()
    }

    /// Deletes all clipboard history (memory and disk).
    pub fn clear_history(&self) {
        let mut state = self.state.borrow_mut();
        state.history = state.history.cleared();
        self.writer.save(state.history.entries());
    }

    /// Re-runs the search for the current query and redraws.
    fn refresh_items(&self) {
        let query = self.ui.query();
        let app_generation = self.apps.generation();
        {
            let mut state = self.state.borrow_mut();
            state.items = match state.mode {
                Mode::Launcher => search::launcher_items(&query, &self.apps.snapshot(), self.paths.home()),
                Mode::Clipboard => search::clipboard_items(&query, &state.history, unix_now()),
            };
            state.selection = Selection::default();
            state.rendered_app_generation = app_generation;
        }
        self.render();
    }

    fn move_selection(&self, delta: isize) {
        {
            let mut state = self.state.borrow_mut();
            let len = state.items.len();
            state.selection = state.selection.moved(delta, len, self.ui.visible_rows());
        }
        self.render();
    }

    fn render(&self) {
        let state = self.state.borrow();
        let range = state.selection.visible_range(state.items.len(), self.ui.visible_rows());
        let icons: Vec<Retained<NSImage>> =
            state.items[range.clone()].iter().map(|item| self.icons.get(&item.icon)).collect();
        let models: Vec<RowModel> = state.items[range.clone()]
            .iter()
            .zip(&icons)
            .zip(range)
            .map(|((item, icon), index)| RowModel {
                title: &item.title,
                subtitle: &item.subtitle,
                icon,
                selected: index == state.selection.selected,
            })
            .collect();
        let preview = (state.mode == Mode::Clipboard).then(|| self.preview_text(&state));
        let preview_model = preview.as_ref().map(|(body, stats, copied_at)| PreviewModel {
            body,
            stats,
            copied_at: *copied_at,
        });
        self.ui.render(&models, preview_model.as_ref());
    }

    /// Body, size line and copy time for the clipboard preview of the selected item.
    fn preview_text(&self, state: &State) -> (String, String, Option<u64>) {
        let selected = state.items.get(state.selection.selected).and_then(|item| item.preview.as_ref());
        match selected {
            Some(preview) => (
                format::preview_body(&preview.text, PREVIEW_MAX_CHARS, PREVIEW_MAX_LINES),
                format::clip_stats(&preview.text),
                Some(preview.copied_at),
            ),
            None if state.history.entries().is_empty() => (EMPTY_HISTORY_MESSAGE.into(), String::new(), None),
            None => (NO_MATCH_MESSAGE.into(), String::new(), None),
        }
    }

    fn execute_selected(&self) {
        let action = {
            let state = self.state.borrow();
            state.items.get(state.selection.selected).map(|item| item.action.clone())
        };
        let Some(action) = action else {
            return;
        };
        self.hide();
        match action {
            Action::Open(path) => open_in_background(path),
            Action::Copy(text) => self.copy_to_clipboard(&text),
            Action::Paste(text) => {
                self.copy_to_clipboard(&text);
                paste_after_delay();
            }
        }
    }

    fn copy_to_clipboard(&self, text: &str) {
        if !pasteboard::write_text(text) {
            eprintln!("クリップボードに書き込めませんでした");
        }
    }

    /// Starts the timer that records clipboard changes and picks up a
    /// finished app scan while the launcher is open.
    pub fn start_monitoring(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let block = RcBlock::new(move |_timer: NonNull<NSTimer>| {
            if let Some(controller) = weak.upgrade() {
                controller.poll();
            }
        });
        // SAFETY: the block is retained by the timer, which the run loop keeps alive.
        unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                CLIPBOARD_POLL_INTERVAL.as_secs_f64(),
                true,
                &block,
            );
        }
    }

    fn poll(&self) {
        let recorded = self.record_clipboard_change() | self.expire_old_entries();
        let mode = self.state.borrow().mode;
        let apps_changed = self.state.borrow().rendered_app_generation != self.apps.generation();
        let needs_refresh = match mode {
            Mode::Clipboard => recorded,
            Mode::Launcher => apps_changed,
        };
        if needs_refresh && self.ui.is_visible() {
            self.refresh_items();
        }
    }

    /// Drops entries past the retention period. Returns whether any expired.
    fn expire_old_entries(&self) -> bool {
        let mut state = self.state.borrow_mut();
        let Some(pruned) = state.history.pruned(unix_now()) else {
            return false;
        };
        self.writer.save(pruned.entries());
        state.history = pruned;
        true
    }

    /// Adds new pasteboard text to the history. Returns whether it changed.
    fn record_clipboard_change(&self) -> bool {
        let count = pasteboard::change_count();
        let mut state = self.state.borrow_mut();
        if count == state.last_change_count {
            return false;
        }
        state.last_change_count = count;
        let Some(updated) = pasteboard::read_text().and_then(|t| state.history.with_copied(&t, unix_now()))
        else {
            return false;
        };
        self.writer.save(updated.entries());
        state.history = updated;
        true
    }
}

/// Opens `path` off the main thread. Launching an app blocks for 100–250 ms,
/// and the hidden panel would stay on screen until the main thread is free.
fn open_in_background(path: PathBuf) {
    let spawned = thread::Builder::new().name("open".into()).spawn(move || open_path(&path));
    if let Err(e) = spawned {
        eprintln!("開く処理を開始できませんでした: {e}");
    }
}

fn open_path(path: &Path) {
    let path = NSString::from_str(&path.to_string_lossy());
    if !NSWorkspace::sharedWorkspace().openURL(&NSURL::fileURLWithPath(&path)) {
        eprintln!("開けませんでした: {path}");
    }
}

/// Sends ⌘V shortly after the panel has gone away. Without Accessibility
/// access the text stays on the clipboard and the system prompt is shown.
fn paste_after_delay() {
    if !keystroke::is_trusted() {
        keystroke::request_trust();
        return;
    }
    let block = RcBlock::new(|_timer: NonNull<NSTimer>| {
        if !keystroke::post_paste() {
            eprintln!("貼り付けイベントを送信できませんでした");
        }
    });
    // SAFETY: the timer retains the block until it fires.
    unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(PASTE_DELAY.as_secs_f64(), false, &block);
    }
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
