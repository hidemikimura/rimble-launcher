//! Objective-C object that receives AppKit callbacks and forwards them to the
//! Rust `Controller`.

use std::rc::{Rc, Weak};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSControl, NSControlTextEditingDelegate, NSTextFieldDelegate, NSTextView, NSWindowDelegate,
};
use objc2_foundation::NSNotification;

use super::controller::{Command, Controller};

pub struct DelegateIvars {
    controller: Weak<Controller>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RimbleEventDelegate"]
    #[ivars = DelegateIvars]
    pub struct EventDelegate;

    unsafe impl NSObjectProtocol for EventDelegate {}

    unsafe impl NSControlTextEditingDelegate for EventDelegate {
        #[unsafe(method(controlTextDidChange:))]
        fn control_text_did_change(&self, _notification: &NSNotification) {
            self.dispatch(|c| c.on_query_changed());
        }

        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn control_text_view_do_command(
            &self,
            _control: &NSControl,
            _view: &NSTextView,
            selector: Sel,
        ) -> Bool {
            let Some(command) = Command::from_selector(selector) else {
                return Bool::NO;
            };
            self.dispatch(|c| c.on_command(command));
            Bool::YES
        }
    }

    unsafe impl NSTextFieldDelegate for EventDelegate {}

    unsafe impl NSWindowDelegate for EventDelegate {
        #[unsafe(method(windowDidResignKey:))]
        fn window_did_resign_key(&self, _notification: &NSNotification) {
            self.dispatch(|c| c.hide());
        }
    }

    /// Menu bar actions.
    impl EventDelegate {
        #[unsafe(method(showLauncher:))]
        fn show_launcher(&self, _sender: Option<&AnyObject>) {
            self.dispatch(|c| c.toggle(super::controller::Mode::Launcher));
        }

        #[unsafe(method(showClipboard:))]
        fn show_clipboard(&self, _sender: Option<&AnyObject>) {
            self.dispatch(|c| c.toggle(super::controller::Mode::Clipboard));
        }

        #[unsafe(method(openConfig:))]
        fn open_config(&self, _sender: Option<&AnyObject>) {
            self.dispatch(|c| c.open_config());
        }
    }
);

impl EventDelegate {
    pub fn new(mtm: MainThreadMarker, controller: Weak<Controller>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(DelegateIvars { controller });
        // SAFETY: NSObject's designated initializer.
        unsafe { msg_send![super(this), init] }
    }

    fn dispatch(&self, f: impl FnOnce(&Rc<Controller>)) {
        if let Some(controller) = self.ivars().controller.upgrade() {
            f(&controller);
        }
    }
}
