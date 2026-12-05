//! Objective-C object that receives the settings window's control actions,
//! table data-source calls and window events, and forwards them to Rust.

use std::rc::{Rc, Weak};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSPopUpButton, NSTableColumn, NSTableView, NSTableViewDataSource, NSWindowDelegate};
use objc2_foundation::{NSInteger, NSNotification, NSString};

use super::{HotkeyTarget, SettingsController};

pub struct TargetIvars {
    controller: Weak<SettingsController>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RimbleSettingsTarget"]
    #[ivars = TargetIvars]
    pub struct SettingsTarget;

    unsafe impl NSObjectProtocol for SettingsTarget {}

    unsafe impl NSTableViewDataSource for SettingsTarget {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn number_of_rows(&self, _table: &NSTableView) -> NSInteger {
            self.with(|c| c.search_paths().len() as NSInteger).unwrap_or(0)
        }

        #[unsafe(method_id(tableView:objectValueForTableColumn:row:))]
        fn object_value(
            &self,
            _table: &NSTableView,
            _column: Option<&NSTableColumn>,
            row: NSInteger,
        ) -> Option<Retained<AnyObject>> {
            let path = self.with(|c| c.search_paths().get(row as usize).cloned()).flatten();
            path.map(|p| Retained::into_super(Retained::into_super(NSString::from_str(&p))))
        }
    }

    unsafe impl NSWindowDelegate for SettingsTarget {
        #[unsafe(method(windowDidResignKey:))]
        fn window_did_resign_key(&self, _notification: &NSNotification) {
            self.with(|c| c.cancel_recording());
        }
    }

    impl SettingsTarget {
        #[unsafe(method(openSettings:))]
        fn open_settings(&self, _sender: Option<&AnyObject>) {
            self.with(|c| c.show());
        }

        #[unsafe(method(recordLauncherHotkey:))]
        fn record_launcher_hotkey(&self, _sender: Option<&AnyObject>) {
            self.with(|c| c.start_recording(HotkeyTarget::Launcher));
        }

        #[unsafe(method(recordClipboardHotkey:))]
        fn record_clipboard_hotkey(&self, _sender: Option<&AnyObject>) {
            self.with(|c| c.start_recording(HotkeyTarget::Clipboard));
        }

        #[unsafe(method(visibleRowsChanged:))]
        fn visible_rows_changed(&self, sender: &NSPopUpButton) {
            let index = sender.indexOfSelectedItem();
            self.with(|c| c.select_visible_rows(index));
        }

        #[unsafe(method(historyLimitChanged:))]
        fn history_limit_changed(&self, sender: &NSPopUpButton) {
            let index = sender.indexOfSelectedItem();
            self.with(|c| c.select_history_limit(index));
        }

        #[unsafe(method(retentionChanged:))]
        fn retention_changed(&self, sender: &NSPopUpButton) {
            let index = sender.indexOfSelectedItem();
            self.with(|c| c.select_retention(index));
        }

        #[unsafe(method(addSearchPath:))]
        fn add_search_path(&self, _sender: Option<&AnyObject>) {
            self.with(|c| c.add_search_paths());
        }

        #[unsafe(method(removeSearchPath:))]
        fn remove_search_path(&self, _sender: Option<&AnyObject>) {
            self.with(|c| c.remove_selected_search_path());
        }

        #[unsafe(method(clearHistory:))]
        fn clear_history(&self, _sender: Option<&AnyObject>) {
            self.with(|c| c.clear_history());
        }

        #[unsafe(method(loginItemChanged:))]
        fn login_item_changed(&self, _sender: Option<&AnyObject>) {
            self.with(|c| c.toggle_login_item());
        }

        #[unsafe(method(updateCheckChanged:))]
        fn update_check_changed(&self, _sender: Option<&AnyObject>) {
            self.with(|c| c.toggle_update_check());
        }

        #[unsafe(method(openConfigFile:))]
        fn open_config_file(&self, _sender: Option<&AnyObject>) {
            self.with(|c| c.open_config_file());
        }
    }
);

impl SettingsTarget {
    pub fn new(mtm: MainThreadMarker, controller: Weak<SettingsController>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TargetIvars { controller });
        // SAFETY: NSObject's designated initializer.
        unsafe { msg_send![super(this), init] }
    }

    fn with<R>(&self, f: impl FnOnce(&Rc<SettingsController>) -> R) -> Option<R> {
        self.ivars().controller.upgrade().map(|c| f(&c))
    }
}
