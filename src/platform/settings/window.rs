//! Builds the settings window: a toolbar-tab window (General / Launcher /
//! Clipboard) in the style of macOS System Settings panes.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSBorderType, NSButton, NSImage, NSPopUpButton, NSScrollView, NSTabViewController,
    NSTabViewControllerTabStyle, NSTabViewItem, NSTableColumn, NSTableView, NSTextField, NSView,
    NSViewController, NSWindow, NSWindowToolbarStyle,
};
use objc2_foundation::{NSSize, NSString};

use super::form::{self, CONTROL_WIDTH, Form, TAB_HEIGHT, TAB_WIDTH};
use super::target::SettingsTarget;
use crate::config::Config;
use crate::settings_choices::{self, index_of};

const RECORDER_WIDTH: f64 = 220.0;
const POPUP_WIDTH: f64 = 160.0;
const TABLE_HEIGHT: f64 = 150.0;
const SMALL_BUTTON_SIZE: f64 = 26.0;
const WIDE_BUTTON_WIDTH: f64 = 200.0;

/// Controls whose state changes after the window is built.
pub struct SettingsViews {
    pub window: Retained<NSWindow>,
    pub launcher_recorder: Retained<NSButton>,
    pub clipboard_recorder: Retained<NSButton>,
    pub login_checkbox: Retained<NSButton>,
    pub update_checkbox: Retained<NSButton>,
    pub paths_table: Retained<NSTableView>,
    pub history_count: Retained<NSTextField>,
    pub visible_rows: Retained<NSPopUpButton>,
    pub history_limit: Retained<NSPopUpButton>,
    pub retention: Retained<NSPopUpButton>,
}

pub fn build(mtm: MainThreadMarker, target: &SettingsTarget, config: &Config) -> SettingsViews {
    let any: &AnyObject = target;
    let GeneralTab { view: general, launcher_recorder, login_checkbox, update_checkbox } =
        general_tab(mtm, any);
    let (launcher, paths_table, visible_rows) = launcher_tab(mtm, target, config);
    let (clipboard, clipboard_recorder, history_limit, retention, history_count) =
        clipboard_tab(mtm, any, config);

    let tabs = NSTabViewController::new(mtm);
    tabs.setTabStyle(NSTabViewControllerTabStyle::Toolbar);
    for (view, title, symbol) in [
        (&*general, "一般", "gearshape"),
        (&*launcher, "ランチャー", "magnifyingglass"),
        (&*clipboard, "クリップボード", "doc.on.clipboard"),
    ] {
        tabs.addTabViewItem(&tab_item(mtm, view, title, symbol));
    }

    let window = NSWindow::windowWithContentViewController(&tabs);
    window.setToolbarStyle(NSWindowToolbarStyle::Preference);
    window.setContentSize(NSSize::new(TAB_WIDTH, TAB_HEIGHT));
    window.setDelegate(Some(ProtocolObject::from_ref(target)));
    // SAFETY: the window is kept by SettingsController for the app's lifetime.
    unsafe { window.setReleasedWhenClosed(false) };
    window.center();

    SettingsViews {
        window,
        launcher_recorder,
        clipboard_recorder,
        login_checkbox,
        update_checkbox,
        paths_table,
        history_count,
        visible_rows,
        history_limit,
        retention,
    }
}

fn tab_item(mtm: MainThreadMarker, view: &NSView, title: &str, symbol: &str) -> Retained<NSTabViewItem> {
    let controller = NSViewController::new(mtm);
    controller.setView(view);
    controller.setTitle(Some(&NSString::from_str(title)));
    controller.setPreferredContentSize(NSSize::new(TAB_WIDTH, TAB_HEIGHT));
    let item = NSTabViewItem::tabViewItemWithViewController(&controller);
    let image =
        NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(symbol), None);
    item.setImage(image.as_deref());
    item
}

struct GeneralTab {
    view: Retained<NSView>,
    launcher_recorder: Retained<NSButton>,
    login_checkbox: Retained<NSButton>,
    update_checkbox: Retained<NSButton>,
}

fn general_tab(mtm: MainThreadMarker, target: &AnyObject) -> GeneralTab {
    let mut form = Form::new(mtm);

    let y = form.row("ログイン時に起動:");
    let login = form::checkbox(mtm, "Rimble Launcher を自動で開く", target, sel!(loginItemChanged:));
    form.place(&login, y, CONTROL_WIDTH, form::ROW_HEIGHT);

    let y = form.row("アップデート:");
    let updates = form::checkbox(mtm, "新しいバージョンを自動で確認する", target, sel!(updateCheckChanged:));
    form.place(&updates, y, CONTROL_WIDTH, form::ROW_HEIGHT);
    form.note(
        "起動後と 1 日 1 回、GitHub に最新版を問い合わせます。\n更新はメニューバーのメニューから行います。",
    );

    let y = form.row("ランチャーのショートカット:");
    let recorder = form::button(mtm, "", target, sel!(recordLauncherHotkey:));
    form.place(&recorder, y, RECORDER_WIDTH, form::ROW_HEIGHT);
    form.note("ボタンを押してから新しいキーの組み合わせを入力します。\nEsc で取り消します。");

    let y = form.row("設定ファイル:");
    let open = form::button(mtm, "設定ファイルを開く", target, sel!(openConfigFile:));
    form.place(&open, y, WIDE_BUTTON_WIDTH, form::ROW_HEIGHT);
    form.note(&format!("Rimble Launcher {}", env!("CARGO_PKG_VERSION")));

    GeneralTab {
        view: form.view.into_super(),
        launcher_recorder: recorder,
        login_checkbox: login,
        update_checkbox: updates,
    }
}

fn launcher_tab(
    mtm: MainThreadMarker,
    target: &SettingsTarget,
    config: &Config,
) -> (Retained<NSView>, Retained<NSTableView>, Retained<NSPopUpButton>) {
    let any: &AnyObject = target;
    let mut form = Form::new(mtm);

    let y = form.row("表示する候補の数:");
    let choices = settings_choices::visible_rows(config.visible_rows);
    let rows =
        form::popup(mtm, &choices, index_of(&choices, &config.visible_rows), any, sel!(visibleRowsChanged:));
    form.place(&rows, y, POPUP_WIDTH, form::ROW_HEIGHT);

    form.row("検索範囲:");
    form.note("標準: /Applications、/System/Applications、~/Applications ほか");
    let table = paths_table(mtm, target);
    let scroll = NSScrollView::initWithFrame(NSScrollView::alloc(mtm), form::rect(0.0, 0.0, 0.0, 0.0));
    scroll.setHasVerticalScroller(true);
    scroll.setBorderType(NSBorderType::BezelBorder);
    scroll.setDocumentView(Some(&table));
    form.place(&scroll, form.cursor(), CONTROL_WIDTH, TABLE_HEIGHT);
    form.advance(TABLE_HEIGHT + 6.0);

    let buttons_y = form.cursor();
    for (index, (symbol, action)) in
        [("plus", sel!(addSearchPath:)), ("minus", sel!(removeSearchPath:))].into_iter().enumerate()
    {
        let image =
            NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(symbol), None)
                .unwrap_or_default();
        // SAFETY: `target` implements the action and outlives the button.
        let button = unsafe { NSButton::buttonWithImage_target_action(&image, Some(any), Some(action), mtm) };
        button.setFrame(form::rect(
            form::CONTROL_X + index as f64 * (SMALL_BUTTON_SIZE + 4.0),
            buttons_y,
            SMALL_BUTTON_SIZE,
            SMALL_BUTTON_SIZE,
        ));
        form.view.addSubview(&button);
    }
    form.advance(SMALL_BUTTON_SIZE + 18.0);
    form.note("追加したフォルダの中を 2 階層下までアプリを探します。");

    (form.view.into_super(), table, rows)
}

fn paths_table(mtm: MainThreadMarker, target: &SettingsTarget) -> Retained<NSTableView> {
    let table = NSTableView::initWithFrame(
        NSTableView::alloc(mtm),
        form::rect(0.0, 0.0, CONTROL_WIDTH, TABLE_HEIGHT),
    );
    let column = NSTableColumn::initWithIdentifier(NSTableColumn::alloc(mtm), &NSString::from_str("path"));
    column.setWidth(CONTROL_WIDTH - 4.0);
    column.setEditable(false);
    table.addTableColumn(&column);
    table.setHeaderView(None);
    // SAFETY: the target outlives the table (both live for the app's lifetime).
    unsafe { table.setDataSource(Some(ProtocolObject::from_ref(target))) };
    table
}

type ClipboardTab = (
    Retained<NSView>,
    Retained<NSButton>,
    Retained<NSPopUpButton>,
    Retained<NSPopUpButton>,
    Retained<NSTextField>,
);

fn clipboard_tab(mtm: MainThreadMarker, target: &AnyObject, config: &Config) -> ClipboardTab {
    let mut form = Form::new(mtm);

    let y = form.row("ビューアのショートカット:");
    let recorder = form::button(mtm, "", target, sel!(recordClipboardHotkey:));
    form.place(&recorder, y, RECORDER_WIDTH, form::ROW_HEIGHT);

    let y = form.row("保持する件数:");
    let limits = settings_choices::history_limits(config.clipboard_history_limit);
    let limit = form::popup(
        mtm,
        &limits,
        index_of(&limits, &config.clipboard_history_limit),
        target,
        sel!(historyLimitChanged:),
    );
    form.place(&limit, y, POPUP_WIDTH, form::ROW_HEIGHT);

    let y = form.row("保持期間:");
    let periods = settings_choices::retention_days(config.clipboard_retention_days);
    let retention = form::popup(
        mtm,
        &periods,
        index_of(&periods, &config.clipboard_retention_days),
        target,
        sel!(retentionChanged:),
    );
    form.place(&retention, y, POPUP_WIDTH, form::ROW_HEIGHT);
    form.note("期間を過ぎたものと、件数を超えた古いものから自動で消えます。");

    let y = form.row("履歴:");
    let clear = form::button(mtm, "すべての履歴を消去…", target, sel!(clearHistory:));
    form.place(&clear, y, WIDE_BUTTON_WIDTH, form::ROW_HEIGHT);
    let count = NSTextField::labelWithString(&NSString::new(), mtm);
    count.setFrame(form::rect(form::CONTROL_X + WIDE_BUTTON_WIDTH + 12.0, y + 4.0, 160.0, 18.0));
    form.view.addSubview(&count);
    form.note("パスワードマネージャが「非公開」にしたコピーは記録しません。");

    (form.view.into_super(), recorder, limit, retention, count)
}
