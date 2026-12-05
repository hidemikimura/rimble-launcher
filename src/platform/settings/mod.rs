//! Settings window. Every change is saved to `config.toml` and applied
//! immediately — no restart needed. The window is built on first use so it
//! costs nothing at startup.

mod form;
mod recorder;
mod target;
mod window;

use std::cell::{OnceCell, RefCell};
use std::path::Path;
use std::ptr::NonNull;
use std::rc::{Rc, Weak};

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSApplication, NSBeep, NSControlStateValueOff, NSControlStateValueOn, NSModalResponseOK, NSOpenPanel,
};
use objc2_foundation::{NSString, NSTimer};

use self::recorder::{KeyCapture, KeyPress};
pub use self::target::SettingsTarget;
use self::window::SettingsViews;
use super::alert;
use super::controller::Controller;
use super::hotkey_manager::HotkeyManager;
use super::login_item::{self, LoginItemState};
use crate::config::Config;
use crate::format;
use crate::hotkey_spec::HotkeySpec;
use crate::paths::Paths;
use crate::settings_choices::{self, Choice};

const RECORDING_TITLE: &str = "キーを入力…";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyTarget {
    Launcher,
    Clipboard,
}

struct Recording {
    target: HotkeyTarget,
    _capture: KeyCapture,
}

pub struct SettingsController {
    mtm: MainThreadMarker,
    paths: Paths,
    app: Rc<Controller>,
    hotkeys: Rc<HotkeyManager>,
    config: RefCell<Config>,
    target: Retained<SettingsTarget>,
    views: OnceCell<SettingsViews>,
    recording: RefCell<Option<Recording>>,
}

impl SettingsController {
    pub fn new(
        mtm: MainThreadMarker,
        paths: Paths,
        config: Config,
        app: Rc<Controller>,
        hotkeys: Rc<HotkeyManager>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            mtm,
            paths,
            app,
            hotkeys,
            config: RefCell::new(config),
            target: SettingsTarget::new(mtm, weak.clone()),
            views: OnceCell::new(),
            recording: RefCell::new(None),
        })
    }

    /// The object that handles `openSettings:` (for the menu bar item).
    pub fn target(&self) -> &SettingsTarget {
        &self.target
    }

    pub fn show(&self) {
        self.app.hide();
        let views = self.views.get_or_init(|| window::build(self.mtm, &self.target, &self.config.borrow()));
        self.refresh();
        NSApplication::sharedApplication(self.mtm).activate();
        views.window.makeKeyAndOrderFront(None);
    }

    fn views(&self) -> Option<&SettingsViews> {
        self.views.get()
    }

    /// Brings every control in line with the current state.
    fn refresh(&self) {
        let Some(views) = self.views() else { return };
        let config = self.config.borrow().clone();
        let recording = self.recording.borrow().as_ref().map(|r| r.target);
        for (button, which, text) in [
            (&views.launcher_recorder, HotkeyTarget::Launcher, &config.launcher_hotkey),
            (&views.clipboard_recorder, HotkeyTarget::Clipboard, &config.clipboard_hotkey),
        ] {
            let title =
                if recording == Some(which) { RECORDING_TITLE.to_string() } else { hotkey_title(text) };
            button.setTitle(&NSString::from_str(&title));
        }
        let login_on = login_item::state() != LoginItemState::Disabled;
        views.login_checkbox.setState(if login_on { NSControlStateValueOn } else { NSControlStateValueOff });
        views.update_checkbox.setState(if config.check_for_updates {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
        views
            .history_count
            .setStringValue(&NSString::from_str(&format!("現在 {} 件", self.app.history_len())));
        sync_popup(
            &views.visible_rows,
            &settings_choices::visible_rows(config.visible_rows),
            config.visible_rows,
        );
        sync_popup(
            &views.history_limit,
            &settings_choices::history_limits(config.clipboard_history_limit),
            config.clipboard_history_limit,
        );
        sync_popup(
            &views.retention,
            &settings_choices::retention_days(config.clipboard_retention_days),
            config.clipboard_retention_days,
        );
        views.paths_table.reloadData();
    }

    /// Saves and applies a changed config, then redraws the window.
    fn update(&self, change: impl FnOnce(&Config) -> Config) {
        let updated = change(&self.config.borrow());
        if updated == *self.config.borrow() {
            return;
        }
        if let Err(e) = updated.save(&self.paths.config_file()) {
            alert::show_error(self.mtm, "設定を保存できませんでした", &e.to_string());
            self.apply_hotkeys(); // may have been suspended for recording
            self.refresh();
            return;
        }
        self.config.replace(updated.clone());
        self.app.apply_config(&updated);
        self.apply_hotkeys();
        self.refresh();
    }

    fn apply_hotkeys(&self) {
        let errors = self.hotkeys.apply(&self.config.borrow());
        if !errors.is_empty() {
            alert::show_error(self.mtm, "ショートカットを登録できませんでした", &errors.join("\n"));
        }
    }

    // --- Shortcut recording ---------------------------------------------

    pub fn start_recording(self: &Rc<Self>, which: HotkeyTarget) {
        self.stop_recording();
        let weak = Rc::downgrade(self);
        let Some(capture) = KeyCapture::start(move |press| on_key_press(&weak, which, press)) else {
            NSBeep();
            return;
        };
        // Our own hotkeys would swallow the very combination being recorded.
        self.hotkeys.suspend();
        self.recording.replace(Some(Recording { target: which, _capture: capture }));
        self.refresh();
    }

    pub fn cancel_recording(&self) {
        if self.stop_recording() {
            self.apply_hotkeys();
            self.refresh();
        }
    }

    /// Removes the key monitor. Returns whether recording was active.
    fn stop_recording(&self) -> bool {
        self.recording.take().is_some()
    }

    fn handle_key_press(&self, which: HotkeyTarget, press: KeyPress) {
        if self.recording.borrow().as_ref().map(|r| r.target) != Some(which) {
            return;
        }
        let KeyPress::Key { key_code, modifiers } = press else {
            self.cancel_recording();
            return;
        };
        let Ok(spec) = HotkeySpec::from_key_press(key_code, modifiers) else {
            NSBeep(); // keep recording until a usable combination is pressed
            return;
        };
        let config = self.config.borrow().clone();
        let other = match which {
            HotkeyTarget::Launcher => config.clipboard_hotkey(),
            HotkeyTarget::Clipboard => config.launcher_hotkey(),
        };
        if other.as_ref() == Ok(&spec) {
            NSBeep(); // already used by the other feature
            return;
        }
        self.stop_recording();
        let value = spec.to_config_string();
        let updated = match which {
            HotkeyTarget::Launcher => Config { launcher_hotkey: value, ..config.clone() },
            HotkeyTarget::Clipboard => Config { clipboard_hotkey: value, ..config.clone() },
        };
        if updated == config {
            // Same shortcut re-recorded: just restore the suspended hotkeys.
            self.apply_hotkeys();
            self.refresh();
        } else {
            self.update(|_| updated);
        }
    }

    // --- Pop-up menus ----------------------------------------------------

    pub fn select_visible_rows(&self, index: isize) {
        let choices = settings_choices::visible_rows(self.config.borrow().visible_rows);
        if let Some(value) = choice_at(&choices, index) {
            self.update(|c| Config { visible_rows: value, ..c.clone() });
        }
    }

    pub fn select_history_limit(&self, index: isize) {
        let choices = settings_choices::history_limits(self.config.borrow().clipboard_history_limit);
        if let Some(value) = choice_at(&choices, index) {
            self.update(|c| Config { clipboard_history_limit: value, ..c.clone() });
        }
    }

    pub fn select_retention(&self, index: isize) {
        let choices = settings_choices::retention_days(self.config.borrow().clipboard_retention_days);
        if let Some(value) = choice_at(&choices, index) {
            self.update(|c| Config { clipboard_retention_days: value, ..c.clone() });
        }
    }

    // --- Search scope ----------------------------------------------------

    pub fn search_paths(&self) -> Vec<String> {
        self.config.borrow().search_paths.clone()
    }

    pub fn add_search_paths(&self) {
        let chosen = choose_folders(self.mtm, self.paths.home());
        if chosen.is_empty() {
            return;
        }
        self.update(|c| {
            let mut paths = c.search_paths.clone();
            chosen.into_iter().filter(|p| !c.search_paths.contains(p)).for_each(|p| paths.push(p));
            Config { search_paths: paths, ..c.clone() }
        });
    }

    pub fn remove_selected_search_path(&self) {
        let Some(row) = self.views().map(|v| v.paths_table.selectedRow()).filter(|r| *r >= 0) else {
            NSBeep();
            return;
        };
        self.update(|c| Config {
            search_paths: c
                .search_paths
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != row as usize)
                .map(|(_, p)| p.clone())
                .collect(),
            ..c.clone()
        });
    }

    // --- Buttons ---------------------------------------------------------

    pub fn clear_history(&self) {
        let count = self.app.history_len();
        let confirmed = alert::confirm_destructive(
            self.mtm,
            "クリップボード履歴をすべて消去しますか？",
            &format!("{count} 件の履歴が削除されます。この操作は取り消せません。"),
            "消去",
        );
        if confirmed {
            self.app.clear_history();
            self.refresh();
        }
    }

    pub fn toggle_update_check(&self) {
        let want = self.views().is_some_and(|v| v.update_checkbox.state() == NSControlStateValueOn);
        self.update(|config| Config { check_for_updates: want, ..config.clone() });
    }

    pub fn toggle_login_item(&self) {
        let want = self.views().is_some_and(|v| v.login_checkbox.state() == NSControlStateValueOn);
        match login_item::set_enabled(want) {
            Ok(LoginItemState::NeedsApproval) => {
                alert::show_error(
                    self.mtm,
                    "ログイン項目の許可が必要です",
                    "システム設定の「ログイン項目」で Rimble Launcher をオンにしてください。",
                );
                login_item::open_system_settings();
            }
            Ok(_) => {}
            Err(e) => alert::show_error(
                self.mtm,
                "ログイン時の起動を変更できませんでした",
                &format!("{e}\n\nscripts/bundle.sh --install でインストールしたアプリから設定してください。"),
            ),
        }
        self.refresh();
    }

    pub fn open_config_file(&self) {
        self.app.open_config();
    }
}

/// Key presses arrive inside AppKit's event-monitor callback; handle them on
/// the next run-loop turn so the monitor can be removed safely.
fn on_key_press(controller: &Weak<SettingsController>, which: HotkeyTarget, press: KeyPress) {
    let controller = controller.clone();
    run_soon(move || {
        if let Some(controller) = controller.upgrade() {
            controller.handle_key_press(which, press);
        }
    });
}

fn run_soon(task: impl FnOnce() + 'static) {
    let slot = RefCell::new(Some(task));
    let block = RcBlock::new(move |_timer: NonNull<NSTimer>| {
        if let Some(task) = slot.borrow_mut().take() {
            task();
        }
    });
    // SAFETY: the timer retains the block until it fires once.
    unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.0, false, &block);
    }
}

fn hotkey_title(config_value: &str) -> String {
    crate::hotkey_spec::parse(config_value).map(HotkeySpec::display).unwrap_or_else(|_| "未設定".into())
}

fn choice_at<T: Copy>(choices: &[Choice<T>], index: isize) -> Option<T> {
    usize::try_from(index).ok().and_then(|i| choices.get(i)).map(|c| c.value)
}

/// Rebuilds a pop-up's items (the custom-value entry may come or go) and
/// selects `current`.
fn sync_popup<T: PartialEq>(popup: &objc2_app_kit::NSPopUpButton, choices: &[Choice<T>], current: T) {
    popup.removeAllItems();
    choices.iter().for_each(|c| popup.addItemWithTitle(&NSString::from_str(&c.label)));
    if let Some(index) = settings_choices::index_of(choices, &current) {
        popup.selectItemAtIndex(index as isize);
    }
}

/// Lets the user pick folders; returns them with the home folder as `~`.
fn choose_folders(mtm: MainThreadMarker, home: &Path) -> Vec<String> {
    let panel = NSOpenPanel::openPanel(mtm);
    panel.setCanChooseFiles(false);
    panel.setCanChooseDirectories(true);
    panel.setAllowsMultipleSelection(true);
    panel.setPrompt(Some(&NSString::from_str("追加")));
    if panel.runModal() != NSModalResponseOK {
        return Vec::new();
    }
    panel
        .URLs()
        .iter()
        .filter_map(|url| url.path())
        .map(|path| format::tilde_path(Path::new(&path.to_string()), home))
        .collect()
}
