//! Rimble Launcher entry point.

use std::process::ExitCode;
use std::rc::Rc;

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

use rimble_launcher::clipboard_history::{self, ClipboardHistory};
use rimble_launcher::config::{self, Config};
use rimble_launcher::history_writer::HistoryWriter;
use rimble_launcher::paths::Paths;
use rimble_launcher::platform::controller::Controller;
use rimble_launcher::platform::hotkey_manager::HotkeyManager;
use rimble_launcher::platform::settings::SettingsController;
use rimble_launcher::platform::status_item;

fn main() -> ExitCode {
    let Some(mtm) = MainThreadMarker::new() else {
        eprintln!("メインスレッドで起動してください");
        return ExitCode::FAILURE;
    };
    match run(mtm) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("Rimble Launcher を起動できません: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(mtm: MainThreadMarker) -> Result<(), String> {
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let paths = Paths::from_env()?;
    let (config, warning) = config::load_or_create(&paths.config_file());
    if let Some(warning) = warning {
        eprintln!("{warning}");
    }
    let history = load_history(&paths, &config);
    let writer = HistoryWriter::spawn(paths.history_file()).map_err(|e| e.to_string())?;
    let controller = Controller::new(mtm, paths.clone(), history, writer, &config);

    let hotkeys = Rc::new(HotkeyManager::install(Rc::downgrade(&controller))?);
    for error in hotkeys.apply(&config) {
        eprintln!("{error}");
    }
    let settings = SettingsController::new(mtm, paths, config.clone(), Rc::clone(&controller), hotkeys);
    let updates = controller.updates();
    let status_item =
        status_item::install(mtm, controller.delegate(), settings.target(), updates.menu_item(), &config);
    updates.attach(status_item);
    updates.start();
    controller.start_monitoring();

    app.run();
    Ok(())
}

fn load_history(paths: &Paths, config: &Config) -> ClipboardHistory {
    let entries = clipboard_history::load_entries(&paths.history_file()).unwrap_or_else(|e| {
        eprintln!("クリップボード履歴を読み込めません（空の履歴で開始します）: {e}");
        Vec::new()
    });
    ClipboardHistory::from_entries(entries, config.clipboard_history_limit)
        .with_max_age(config.clipboard_max_age_secs())
}
