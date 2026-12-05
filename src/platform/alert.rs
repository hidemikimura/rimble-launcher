//! Modal alerts for errors and confirmations.

use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSAlertStyle};
use objc2_foundation::NSString;

/// Shows an error message with an OK button.
pub fn show_error(mtm: MainThreadMarker, message: &str, detail: &str) {
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(message));
    alert.setInformativeText(&NSString::from_str(detail));
    alert.runModal();
}

/// Asks the user to confirm a destructive action. Returns `true` on confirm.
pub fn confirm_destructive(mtm: MainThreadMarker, message: &str, detail: &str, action: &str) -> bool {
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(message));
    alert.setInformativeText(&NSString::from_str(detail));
    let confirm = alert.addButtonWithTitle(&NSString::from_str(action));
    confirm.setHasDestructiveAction(true);
    alert.addButtonWithTitle(&NSString::from_str("キャンセル"));
    alert.runModal() == NSAlertFirstButtonReturn
}
