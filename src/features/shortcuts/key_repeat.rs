//! Whether the key being handled is an auto-repeat (`KeyboardEvent.repeat`). GPUI's keystroke
//! observers do not say, so on macOS the application's current event is asked.

#[cfg(target_os = "macos")]
pub(super) fn is_held() -> bool {
    use std::ffi::{c_char, c_void};

    const KEY_DOWN: usize = 10;

    #[link(name = "objc")]
    unsafe extern "C" {
        fn sel_registerName(name: *const c_char) -> *const c_void;
        fn objc_msgSend();
    }
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {
        /// Null until the application object exists, as in headless tests.
        static NSApp: *const c_void;
    }

    type Send<R> = unsafe extern "C" fn(*const c_void, *const c_void) -> R;

    // SAFETY: called on the main thread from a keystroke observer. Each selector is sent with its
    // declared return type, a message to nil returns zero, and `isARepeat` is only sent to a key
    // down event.
    unsafe {
        let send = objc_msgSend as unsafe extern "C" fn();
        let object = std::mem::transmute::<unsafe extern "C" fn(), Send<*const c_void>>(send);
        let number = std::mem::transmute::<unsafe extern "C" fn(), Send<usize>>(send);
        let flag = std::mem::transmute::<unsafe extern "C" fn(), Send<u8>>(send);
        if NSApp.is_null() {
            return false;
        }
        let event = object(NSApp, sel_registerName(c"currentEvent".as_ptr()));
        !event.is_null()
            && number(event, sel_registerName(c"type".as_ptr())) == KEY_DOWN
            && flag(event, sel_registerName(c"isARepeat".as_ptr())) != 0
    }
}

#[cfg(not(target_os = "macos"))]
static HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Elsewhere the key event itself says it. The frame captures every key down before the
/// keystroke observers run.
pub fn note_key_down(event: &gpui::KeyDownEvent) {
    #[cfg(not(target_os = "macos"))]
    HELD.store(event.is_held, std::sync::atomic::Ordering::Relaxed);
    #[cfg(target_os = "macos")]
    let _ = event;
}

#[cfg(not(target_os = "macos"))]
pub(super) fn is_held() -> bool {
    HELD.load(std::sync::atomic::Ordering::Relaxed)
}
