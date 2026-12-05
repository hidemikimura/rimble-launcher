//! System-wide hotkeys via Carbon `RegisterEventHotKey` (no Accessibility
//! permission needed). Events arrive on the main run loop.

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr;

use crate::hotkey_spec::HotkeySpec;

type OSStatus = i32;
type EventTargetRef = *mut c_void;
type EventHandlerCallRef = *mut c_void;
type EventRef = *mut c_void;
type EventHandlerRef = *mut c_void;
type EventHotKeyRef = *mut c_void;
type EventHandlerProc = extern "C" fn(EventHandlerCallRef, EventRef, *mut c_void) -> OSStatus;

#[repr(C)]
struct EventTypeSpec {
    event_class: u32,
    event_kind: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct EventHotKeyId {
    signature: u32,
    id: u32,
}

const fn four_char_code(code: &[u8; 4]) -> u32 {
    (code[0] as u32) << 24 | (code[1] as u32) << 16 | (code[2] as u32) << 8 | code[3] as u32
}

const NO_ERR: OSStatus = 0;
const EVENT_CLASS_KEYBOARD: u32 = four_char_code(b"keyb");
const EVENT_HOT_KEY_PRESSED: u32 = 5;
const EVENT_PARAM_DIRECT_OBJECT: u32 = four_char_code(b"----");
const TYPE_EVENT_HOT_KEY_ID: u32 = four_char_code(b"hkid");
const SIGNATURE: u32 = four_char_code(b"RMBL");

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> EventTargetRef;
    fn InstallEventHandler(
        target: EventTargetRef,
        handler: EventHandlerProc,
        num_types: u32,
        list: *const EventTypeSpec,
        user_data: *mut c_void,
        out_ref: *mut EventHandlerRef,
    ) -> OSStatus;
    fn RegisterEventHotKey(
        key_code: u32,
        modifiers: u32,
        id: EventHotKeyId,
        target: EventTargetRef,
        options: u32,
        out_ref: *mut EventHotKeyRef,
    ) -> OSStatus;
    fn UnregisterEventHotKey(hot_key: EventHotKeyRef) -> OSStatus;
    fn GetEventParameter(
        event: EventRef,
        name: u32,
        desired_type: u32,
        actual_type: *mut u32,
        buffer_size: usize,
        actual_size: *mut usize,
        data: *mut c_void,
    ) -> OSStatus;
}

type HotkeyCallback = Box<dyn Fn(u32)>;

thread_local! {
    static CALLBACK: RefCell<Option<HotkeyCallback>> = RefCell::new(None);
}

/// A registered hotkey; unregistered when dropped.
pub struct Hotkey {
    reference: EventHotKeyRef,
}

impl Drop for Hotkey {
    fn drop(&mut self) {
        // SAFETY: `reference` came from a successful RegisterEventHotKey.
        unsafe { UnregisterEventHotKey(self.reference) };
    }
}

/// Installs the handler that calls `callback` with the id of each pressed
/// hotkey. Call once, on the main thread, before `register`.
pub fn install_handler(callback: impl Fn(u32) + 'static) -> Result<(), String> {
    CALLBACK.with(|slot| *slot.borrow_mut() = Some(Box::new(callback)));
    let spec = EventTypeSpec { event_class: EVENT_CLASS_KEYBOARD, event_kind: EVENT_HOT_KEY_PRESSED };
    // SAFETY: `spec` outlives the call; the handler is a 'static fn.
    let status = unsafe {
        InstallEventHandler(
            GetApplicationEventTarget(),
            handle_event,
            1,
            &spec,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    };
    check(status, "InstallEventHandler")
}

/// Registers `spec` under `id`. Fails if another app already owns it.
pub fn register(id: u32, spec: &HotkeySpec) -> Result<Hotkey, String> {
    let hotkey_id = EventHotKeyId { signature: SIGNATURE, id };
    let mut reference: EventHotKeyRef = ptr::null_mut();
    // SAFETY: out-pointer is valid; target is the application target.
    let status = unsafe {
        RegisterEventHotKey(
            spec.key_code,
            spec.modifiers.carbon_mask(),
            hotkey_id,
            GetApplicationEventTarget(),
            0,
            &mut reference,
        )
    };
    check(status, "RegisterEventHotKey").map(|()| Hotkey { reference })
}

fn check(status: OSStatus, what: &str) -> Result<(), String> {
    if status == NO_ERR { Ok(()) } else { Err(format!("{what} failed (OSStatus {status})")) }
}

extern "C" fn handle_event(_next: EventHandlerCallRef, event: EventRef, _user: *mut c_void) -> OSStatus {
    let mut hotkey_id = EventHotKeyId::default();
    // SAFETY: buffer is a correctly sized EventHotKeyID.
    let status = unsafe {
        GetEventParameter(
            event,
            EVENT_PARAM_DIRECT_OBJECT,
            TYPE_EVENT_HOT_KEY_ID,
            ptr::null_mut(),
            size_of::<EventHotKeyId>(),
            ptr::null_mut(),
            (&raw mut hotkey_id).cast(),
        )
    };
    if status != NO_ERR || hotkey_id.signature != SIGNATURE {
        return status;
    }
    CALLBACK.with(|slot| {
        if let Some(callback) = slot.borrow().as_ref() {
            callback(hotkey_id.id);
        }
    });
    NO_ERR
}
