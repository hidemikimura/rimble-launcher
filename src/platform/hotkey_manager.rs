//! Owns the registered global hotkeys so they can be changed at runtime.

use std::cell::RefCell;
use std::rc::Weak;

use super::controller::{Controller, Mode};
use super::hotkey::{self, Hotkey};
use crate::config::Config;
use crate::hotkey_spec::HotkeySpec;

const LAUNCHER_HOTKEY_ID: u32 = 1;
const CLIPBOARD_HOTKEY_ID: u32 = 2;

pub struct HotkeyManager {
    registered: RefCell<Vec<Hotkey>>,
}

impl HotkeyManager {
    /// Installs the Carbon handler that routes presses to `controller`.
    pub fn install(controller: Weak<Controller>) -> Result<Self, String> {
        hotkey::install_handler(move |id| {
            let Some(controller) = controller.upgrade() else { return };
            match id {
                LAUNCHER_HOTKEY_ID => controller.toggle(Mode::Launcher),
                CLIPBOARD_HOTKEY_ID => controller.toggle(Mode::Clipboard),
                _ => {}
            }
        })?;
        Ok(Self { registered: RefCell::new(Vec::new()) })
    }

    /// Replaces the registered hotkeys with those in `config`. Returns a
    /// user-facing message for each hotkey that could not be used.
    pub fn apply(&self, config: &Config) -> Vec<String> {
        self.suspend();
        let wanted = [
            (LAUNCHER_HOTKEY_ID, "ランチャー", config.launcher_hotkey()),
            (CLIPBOARD_HOTKEY_ID, "クリップボード履歴", config.clipboard_hotkey()),
        ];
        let mut errors = Vec::new();
        let registered = wanted
            .into_iter()
            .filter_map(|(id, label, spec)| match spec.and_then(|s| register(id, &s)) {
                Ok(hotkey) => Some(hotkey),
                Err(e) => {
                    errors.push(format!("{label}のショートカットを使えません: {e}"));
                    None
                }
            })
            .collect();
        self.registered.replace(registered);
        errors
    }

    /// Unregisters all hotkeys (e.g. while the user records a new one).
    pub fn suspend(&self) {
        self.registered.replace(Vec::new());
    }
}

fn register(id: u32, spec: &HotkeySpec) -> Result<Hotkey, String> {
    hotkey::register(id, spec).map_err(|e| format!("{e}（他のアプリが使用中かもしれません）"))
}
