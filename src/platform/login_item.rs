//! "Open at login" via `SMAppService` (works only for the bundled .app).

use objc2_service_management::{SMAppService, SMAppServiceStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginItemState {
    Enabled,
    /// Registered, but the user must allow it in System Settings.
    NeedsApproval,
    Disabled,
}

pub fn state() -> LoginItemState {
    // SAFETY: plain status query on the main app service.
    let status = unsafe { SMAppService::mainAppService().status() };
    match status {
        SMAppServiceStatus::Enabled => LoginItemState::Enabled,
        SMAppServiceStatus::RequiresApproval => LoginItemState::NeedsApproval,
        _ => LoginItemState::Disabled,
    }
}

/// Turns open-at-login on or off. Returns a user-facing error on failure.
pub fn set_enabled(enabled: bool) -> Result<LoginItemState, String> {
    // SAFETY: registering the running app's own bundle.
    let result = unsafe {
        let service = SMAppService::mainAppService();
        if enabled { service.registerAndReturnError() } else { service.unregisterAndReturnError() }
    };
    result.map_err(|e| e.localizedDescription().to_string())?;
    Ok(state())
}

/// Opens System Settings › General › Login Items.
pub fn open_system_settings() {
    // SAFETY: no arguments; opens System Settings.
    unsafe { SMAppService::openSystemSettingsLoginItems() };
}
