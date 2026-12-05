//! Menu bar icon with a small menu (the app has no Dock icon).

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSApplication, NSImage, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::NSString;

use crate::config::Config;

pub const STATUS_SYMBOL: &str = "sparkle.magnifyingglass";
/// Position of "設定…" in the menu entries below.
const SETTINGS_INDEX: usize = 3;

/// `target` handles the panel actions, `settings` handles `openSettings:`;
/// `update_item` (check for / install updates) is placed above the settings.
pub fn install(
    mtm: MainThreadMarker,
    target: &AnyObject,
    settings: &AnyObject,
    update_item: &NSMenuItem,
    config: &Config,
) -> Retained<NSStatusItem> {
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    if let Some(button) = item.button(mtm) {
        let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str(STATUS_SYMBOL),
            Some(&NSString::from_str("Rimble Launcher")),
        );
        button.setImage(image.as_deref());
    }

    let menu = NSMenu::new(mtm);
    let app = NSApplication::sharedApplication(mtm);
    let entries: [(String, Option<Sel>, Option<&AnyObject>); 6] = [
        (format!("ランチャーを開く ({})", config.launcher_hotkey), Some(sel!(showLauncher:)), Some(target)),
        (
            format!("クリップボード履歴 ({})", config.clipboard_hotkey),
            Some(sel!(showClipboard:)),
            Some(target),
        ),
        (String::new(), None, None),
        ("設定…".into(), Some(sel!(openSettings:)), Some(settings)),
        (String::new(), None, None),
        ("Rimble Launcher を終了".into(), Some(sel!(terminate:)), Some(&app)),
    ];
    for (index, (title, action, item_target)) in entries.into_iter().enumerate() {
        if index == SETTINGS_INDEX {
            menu.addItem(update_item);
        }
        menu.addItem(&menu_item(mtm, &title, action, item_target));
    }
    item.setMenu(Some(&menu));
    item
}

fn menu_item(
    mtm: MainThreadMarker,
    title: &str,
    action: Option<Sel>,
    target: Option<&AnyObject>,
) -> Retained<NSMenuItem> {
    let Some(action) = action else {
        return NSMenuItem::separatorItem(mtm);
    };
    // SAFETY: the action selector is implemented by `target`.
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            Some(action),
            &NSString::new(),
        )
    };
    // SAFETY: targets live for the whole app lifetime.
    unsafe { item.setTarget(target) };
    item
}
