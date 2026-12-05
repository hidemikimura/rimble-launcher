//! Synthesizing ⌘V into the frontmost app (requires Accessibility access).

use std::ffi::c_void;

use objc2::rc::Retained;
use objc2_foundation::{NSDictionary, NSNumber, NSString};

const KEY_CODE_V: u16 = 9;
const EVENT_FLAG_COMMAND: u64 = 0x0010_0000;
const EVENT_SOURCE_STATE_HID_SYSTEM: i32 = 1;
const HID_EVENT_TAP: u32 = 0;
const TRUSTED_CHECK_PROMPT_KEY: &str = "AXTrustedCheckOptionPrompt";

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> u8;
    fn CGEventSourceCreate(state_id: i32) -> *mut c_void;
    fn CGEventCreateKeyboardEvent(source: *mut c_void, key: u16, key_down: bool) -> *mut c_void;
    fn CGEventSetFlags(event: *mut c_void, flags: u64);
    fn CGEventPost(tap: u32, event: *mut c_void);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(object: *const c_void);
}

/// Whether this process may post keyboard events.
pub fn is_trusted() -> bool {
    // SAFETY: plain query without arguments.
    unsafe { AXIsProcessTrusted() != 0 }
}

/// Shows the system prompt that leads the user to grant Accessibility access.
pub fn request_trust() {
    let key = NSString::from_str(TRUSTED_CHECK_PROMPT_KEY);
    let value = NSNumber::new_bool(true);
    let options: Retained<NSDictionary<NSString, NSNumber>> = NSDictionary::from_slices(&[&*key], &[&*value]);
    // SAFETY: NSDictionary is toll-free bridged to CFDictionary and outlives the call.
    unsafe {
        AXIsProcessTrustedWithOptions(Retained::as_ptr(&options).cast());
    }
}

/// Posts ⌘V key-down and key-up events. Returns `false` if events could not
/// be created.
pub fn post_paste() -> bool {
    // SAFETY: every created CF object is checked for null and released once.
    unsafe {
        let source = CGEventSourceCreate(EVENT_SOURCE_STATE_HID_SYSTEM);
        if source.is_null() {
            return false;
        }
        let posted = [true, false].iter().all(|&down| {
            let event = CGEventCreateKeyboardEvent(source, KEY_CODE_V, down);
            if event.is_null() {
                return false;
            }
            CGEventSetFlags(event, EVENT_FLAG_COMMAND);
            CGEventPost(HID_EVENT_TAP, event);
            CFRelease(event);
            true
        });
        CFRelease(source);
        posted
    }
}
