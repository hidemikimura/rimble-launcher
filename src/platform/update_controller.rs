//! Drives updates from the main thread: automatic checks (shortly after launch,
//! then daily), the menu bar item, alerts for manual checks, and the install.
//! Network and file work runs on a background thread; its result is collected
//! by a short-lived timer.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::ptr::NonNull;
use std::rc::{Rc, Weak};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSApplication, NSImage, NSMenuItem, NSStatusItem};
use objc2_foundation::{NSString, NSTimer};

use super::alert;
use super::status_item::STATUS_SYMBOL;
use super::updater::{self, APP_VERSION};
use crate::update::Manifest;
use crate::update_state::{MenuAction, Notice, UpdateState};

/// First automatic check, a moment after launch so startup stays fast.
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(5);
const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
const RESULT_POLL_INTERVAL: Duration = Duration::from_millis(300);
const UPDATE_AVAILABLE_SYMBOL: &str = "arrow.down.circle";

enum JobResult {
    Checked(Result<Manifest, String>),
    Installed(Result<PathBuf, String>),
}

pub struct UpdateController {
    mtm: MainThreadMarker,
    state: RefCell<UpdateState>,
    target: Retained<UpdateTarget>,
    menu_item: Retained<NSMenuItem>,
    status_item: RefCell<Option<Retained<NSStatusItem>>>,
    job: RefCell<Option<Receiver<JobResult>>>,
    auto_check: Cell<bool>,
}

impl UpdateController {
    pub fn new(mtm: MainThreadMarker, auto_check: bool) -> Rc<Self> {
        Rc::new_cyclic(|weak| {
            let target = UpdateTarget::new(mtm, weak.clone());
            // SAFETY: `updateMenuChosen:` is implemented by the target, which lives as long as the item.
            let menu_item = unsafe {
                let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::new(),
                    Some(sel!(updateMenuChosen:)),
                    &NSString::new(),
                );
                item.setTarget(Some(&target));
                item
            };
            Self {
                mtm,
                state: RefCell::new(UpdateState::default()),
                target,
                menu_item,
                status_item: RefCell::new(None),
                job: RefCell::new(None),
                auto_check: Cell::new(auto_check),
            }
        })
    }

    /// The item to put in the menu bar menu.
    pub fn menu_item(&self) -> &NSMenuItem {
        &self.menu_item
    }

    /// Lets the controller mark the menu bar icon when an update is available.
    pub fn attach(&self, status_item: Retained<NSStatusItem>) {
        self.status_item.replace(Some(status_item));
        self.refresh_menu();
    }

    pub fn set_auto_check(&self, enabled: bool) {
        self.auto_check.set(enabled);
    }

    /// Schedules the first automatic check and the daily ones after it.
    pub fn start(self: &Rc<Self>) {
        self.refresh_menu();
        schedule(self, FIRST_CHECK_DELAY, false, |c| c.check(false));
        schedule(self, CHECK_INTERVAL, true, |c| c.check(false));
    }

    fn on_menu_chosen(self: &Rc<Self>) {
        let (_, action) = self.state.borrow().menu_entry();
        match action {
            MenuAction::Check => self.check(true),
            MenuAction::Install => self.install(),
            MenuAction::Disabled => {}
        }
    }

    fn check(self: &Rc<Self>, manual: bool) {
        if !manual && !self.auto_check.get() {
            return;
        }
        let Some(next) = self.state.borrow().checking(manual) else {
            return;
        };
        self.state.replace(next);
        self.run_job(|| JobResult::Checked(updater::check()));
    }

    fn install(self: &Rc<Self>) {
        let Some((next, manifest)) = self.state.borrow().installing() else {
            return;
        };
        self.state.replace(next);
        self.run_job(move || JobResult::Installed(updater::install(&manifest)));
    }

    fn run_job(self: &Rc<Self>, work: impl FnOnce() -> JobResult + Send + 'static) {
        self.refresh_menu();
        let (sender, receiver) = mpsc::channel();
        self.job.replace(Some(receiver));
        let spawned = thread::Builder::new().name("updater".into()).spawn(move || {
            let _ = sender.send(work());
        });
        if let Err(e) = spawned {
            self.job.replace(None);
            self.finish(JobResult::Checked(Err(format!("更新の処理を開始できません: {e}"))));
            return;
        }
        let weak = Rc::downgrade(self);
        let block = RcBlock::new(move |timer: NonNull<NSTimer>| {
            let done = weak.upgrade().is_none_or(|c| c.poll_job());
            if done {
                // SAFETY: the timer is valid while its block runs.
                unsafe { timer.as_ref() }.invalidate();
            }
        });
        // SAFETY: the run loop keeps the timer (and so the block) alive until invalidated.
        unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                RESULT_POLL_INTERVAL.as_secs_f64(),
                true,
                &block,
            );
        }
    }

    /// Returns whether the job has finished.
    fn poll_job(&self) -> bool {
        let received = match self.job.borrow().as_ref().map(Receiver::try_recv) {
            Some(Ok(result)) => result,
            Some(Err(TryRecvError::Empty)) => return false,
            Some(Err(TryRecvError::Disconnected)) | None => {
                JobResult::Checked(Err("更新の処理が途中で終了しました".into()))
            }
        };
        self.job.replace(None);
        self.finish(received);
        true
    }

    fn finish(&self, result: JobResult) {
        match result {
            JobResult::Checked(result) => {
                let (next, notice) = self.state.borrow().finished(result, APP_VERSION);
                self.state.replace(next);
                self.refresh_menu();
                self.tell(notice);
            }
            JobResult::Installed(Ok(bundle)) => self.relaunch(&bundle),
            JobResult::Installed(Err(error)) => {
                let next = self.state.borrow().install_failed();
                self.state.replace(next);
                self.refresh_menu();
                self.show_error("アップデートをインストールできませんでした", &error);
            }
        }
    }

    fn tell(&self, notice: Notice) {
        match notice {
            Notice::Silent => {}
            Notice::UpToDate => {
                self.show_info("最新版です", &format!("Rimble Launcher {APP_VERSION} は最新です。"))
            }
            Notice::Failed(error) => self.show_error("アップデートを確認できませんでした", &error),
            Notice::Available(manifest) => {
                if self.ask_to_install(&manifest) {
                    self.install_from_alert();
                }
            }
        }
    }

    /// Installing needs an `Rc`; the target holds the weak reference to upgrade.
    fn install_from_alert(&self) {
        if let Some(controller) = self.target.ivars().controller.upgrade() {
            controller.install();
        }
    }

    fn relaunch(&self, bundle: &std::path::Path) {
        match updater::relaunch(bundle) {
            Ok(()) => NSApplication::sharedApplication(self.mtm).terminate(None),
            Err(error) => self.show_error("アップデートしました。手動で起動し直してください", &error),
        }
    }

    fn refresh_menu(&self) {
        let (title, action) = self.state.borrow().menu_entry();
        self.menu_item.setTitle(&NSString::from_str(&title));
        self.menu_item.setEnabled(action != MenuAction::Disabled);
        let symbol = if action == MenuAction::Install { UPDATE_AVAILABLE_SYMBOL } else { STATUS_SYMBOL };
        if let Some(button) = self.status_item.borrow().as_ref().and_then(|item| item.button(self.mtm)) {
            let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str(symbol),
                Some(&NSString::from_str("Rimble Launcher")),
            );
            button.setImage(image.as_deref());
        }
    }

    fn ask_to_install(&self, manifest: &Manifest) -> bool {
        let alert = self.alert(
            &format!("Rimble Launcher {} が公開されています", manifest.version),
            &format!("今のバージョンは {APP_VERSION} です。更新すると Rimble Launcher を再起動します。"),
        );
        alert.addButtonWithTitle(&NSString::from_str("更新して再起動"));
        alert.addButtonWithTitle(&NSString::from_str("あとで"));
        alert.runModal() == NSAlertFirstButtonReturn
    }

    fn show_info(&self, message: &str, detail: &str) {
        self.alert(message, detail).runModal();
    }

    fn show_error(&self, message: &str, detail: &str) {
        NSApplication::sharedApplication(self.mtm).activate();
        alert::show_error(self.mtm, message, detail);
    }

    /// An alert in front of other apps (this app has no windows of its own).
    fn alert(&self, message: &str, detail: &str) -> Retained<NSAlert> {
        NSApplication::sharedApplication(self.mtm).activate();
        let alert = NSAlert::new(self.mtm);
        alert.setMessageText(&NSString::from_str(message));
        alert.setInformativeText(&NSString::from_str(detail));
        alert
    }
}

/// Runs `action` after `delay` (and every `delay` if `repeats`) while the controller lives.
fn schedule(
    controller: &Rc<UpdateController>,
    delay: Duration,
    repeats: bool,
    action: fn(&Rc<UpdateController>),
) {
    let weak = Rc::downgrade(controller);
    let block = RcBlock::new(move |_timer: NonNull<NSTimer>| {
        if let Some(controller) = weak.upgrade() {
            action(&controller);
        }
    });
    // SAFETY: the run loop keeps the timer (and so the block) alive.
    unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(delay.as_secs_f64(), repeats, &block);
    }
}

pub struct UpdateTargetIvars {
    controller: Weak<UpdateController>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RimbleUpdateTarget"]
    #[ivars = UpdateTargetIvars]
    pub struct UpdateTarget;

    unsafe impl NSObjectProtocol for UpdateTarget {}

    impl UpdateTarget {
        #[unsafe(method(updateMenuChosen:))]
        fn update_menu_chosen(&self, _sender: Option<&AnyObject>) {
            if let Some(controller) = self.ivars().controller.upgrade() {
                controller.on_menu_chosen();
            }
        }
    }
);

impl UpdateTarget {
    fn new(mtm: MainThreadMarker, controller: Weak<UpdateController>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(UpdateTargetIvars { controller });
        // SAFETY: NSObject's designated initializer.
        unsafe { msg_send![super(this), init] }
    }
}
