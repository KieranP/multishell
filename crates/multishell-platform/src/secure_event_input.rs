//! The Mac's one switch for secure keyboard entry, which only Carbon has.
//! docs/develop/unsafe-code.md lists the safe ways tried.
#![expect(unsafe_code, reason = "no crate wraps these two calls")]

use objc2::MainThreadMarker;

use super::secure_keyboard::KeyboardSwitch;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn EnableSecureEventInput() -> i32;
    fn DisableSecureEventInput() -> i32;
}

const NO_ERROR: i32 = 0;

pub(super) struct SecureEventInput {
    _main_thread: MainThreadMarker,
}

impl SecureEventInput {
    /// `None` off the main thread, the only one Carbon may be called on.
    pub(super) fn new() -> Option<SecureEventInput> {
        Some(SecureEventInput {
            _main_thread: MainThreadMarker::new()?,
        })
    }
}

impl KeyboardSwitch for SecureEventInput {
    fn turn_on(&self) -> bool {
        // SAFETY: it takes nothing and returns a status. `self` exists only on
        // the main thread and cannot leave it.
        let status = unsafe { EnableSecureEventInput() };
        status == NO_ERROR
    }

    fn turn_off(&self) -> bool {
        // SAFETY: as for turning it on. One call too many is an error status.
        let status = unsafe { DisableSecureEventInput() };
        status == NO_ERROR
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_no_switch_to_turn_off_the_main_thread() {
        let is_there = std::thread::spawn(|| SecureEventInput::new().is_some());
        assert!(!is_there.join().unwrap());
    }
}
