//! Captures the next key press in the app (used to record a new shortcut).

use std::ptr::{self, NonNull};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags};

use crate::hotkey_spec::Modifiers;

/// Virtual key codes that cancel recording when pressed without modifiers.
const CANCEL_KEY_CODES: [u16; 2] = [53 /* escape */, 51 /* delete */];

/// What the user pressed while recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyPress {
    Cancel,
    Key { key_code: u32, modifiers: Modifiers },
}

/// An active local key-down monitor; removed when dropped.
pub struct KeyCapture {
    monitor: Retained<AnyObject>,
}

impl KeyCapture {
    /// Swallows key-down events and passes each one to `on_press`.
    pub fn start(on_press: impl Fn(KeyPress) + 'static) -> Option<Self> {
        let block = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
            // SAFETY: AppKit passes a valid event for the duration of the call.
            let event = unsafe { event.as_ref() };
            on_press(classify(event));
            ptr::null_mut()
        });
        // SAFETY: the block is retained by AppKit until the monitor is removed.
        let monitor =
            unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &block) };
        monitor.map(|monitor| Self { monitor })
    }
}

impl Drop for KeyCapture {
    fn drop(&mut self) {
        // SAFETY: `monitor` came from addLocalMonitorForEventsMatchingMask.
        unsafe { NSEvent::removeMonitor(&self.monitor) };
    }
}

fn classify(event: &NSEvent) -> KeyPress {
    let flags = event.modifierFlags();
    let modifiers = Modifiers {
        command: flags.contains(NSEventModifierFlags::Command),
        shift: flags.contains(NSEventModifierFlags::Shift),
        option: flags.contains(NSEventModifierFlags::Option),
        control: flags.contains(NSEventModifierFlags::Control),
    };
    let key_code = event.keyCode();
    if modifiers == Modifiers::default() && CANCEL_KEY_CODES.contains(&key_code) {
        return KeyPress::Cancel;
    }
    KeyPress::Key { key_code: u32::from(key_code), modifiers }
}
