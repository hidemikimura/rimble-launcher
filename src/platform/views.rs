//! Custom AppKit classes used by the panel.

use objc2::rc::Retained;
use objc2::runtime::{Bool, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSEvent, NSEventModifierFlags, NSPanel, NSView, NSWindowStyleMask,
};
use objc2_foundation::NSRect;

define_class!(
    /// A borderless, non-activating panel that can still take keyboard focus,
    /// so the app the user was in stays frontmost (needed for pasting).
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "RimbleLauncherPanel"]
    pub struct LauncherPanel;

    impl LauncherPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            true
        }

        /// The app has no Edit menu, so standard text-editing shortcuts are
        /// routed to the field editor here.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> Bool {
            if let Some(action) = edit_action(event) {
                let app = NSApplication::sharedApplication(self.mtm());
                // SAFETY: standard responder actions sent to the first responder.
                let handled = unsafe { app.sendAction_to_from(action, None, Some(self)) };
                return Bool::new(handled);
            }
            // SAFETY: forwarding to NSPanel's implementation.
            unsafe { msg_send![super(self), performKeyEquivalent: event] }
        }
    }
);

/// Maps ⌘A / ⌘C / ⌘V / ⌘X / ⌘Z / ⇧⌘Z to their responder actions.
fn edit_action(event: &NSEvent) -> Option<Sel> {
    let flags = event.modifierFlags() & NSEventModifierFlags::DeviceIndependentFlagsMask;
    let shift = flags.contains(NSEventModifierFlags::Shift);
    let only_command = (flags - NSEventModifierFlags::Shift) == NSEventModifierFlags::Command;
    if !only_command {
        return None;
    }
    let key = event.charactersIgnoringModifiers()?.to_string().to_lowercase();
    match (key.as_str(), shift) {
        ("a", false) => Some(sel!(selectAll:)),
        ("c", false) => Some(sel!(copy:)),
        ("v", false) => Some(sel!(paste:)),
        ("x", false) => Some(sel!(cut:)),
        ("z", false) => Some(sel!(undo:)),
        ("z", true) => Some(sel!(redo:)),
        _ => None,
    }
}

impl LauncherPanel {
    pub fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        // SAFETY: designated NSPanel initializer with valid arguments.
        unsafe {
            msg_send![
                Self::alloc(mtm),
                initWithContentRect: frame,
                styleMask: style,
                backing: NSBackingStoreType::Buffered,
                defer: false
            ]
        }
    }
}

define_class!(
    /// An NSView whose origin is at the top-left, which makes the
    /// top-anchored list layout straightforward.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "RimbleFlippedView"]
    pub struct FlippedView;

    impl FlippedView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

impl FlippedView {
    pub fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        // SAFETY: designated NSView initializer.
        unsafe { msg_send![Self::alloc(mtm), initWithFrame: frame] }
    }
}
