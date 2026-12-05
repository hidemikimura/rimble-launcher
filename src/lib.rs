//! Rimble Launcher: a fast, lightweight keyboard launcher and clipboard
//! history for Apple Silicon Macs running macOS 26 or later.

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
compile_error!("Rimble Launcher supports only Apple Silicon (aarch64) macOS.");

pub mod apps;
pub mod calc;
pub mod clipboard_history;
pub mod config;
pub mod format;
pub mod fuzzy;
pub mod history_writer;
pub mod hotkey_spec;
pub mod paths;
pub mod platform;
pub mod search;
pub mod selection;
pub mod settings_choices;
pub mod update;
pub mod update_state;

#[cfg(test)]
mod test_support;
