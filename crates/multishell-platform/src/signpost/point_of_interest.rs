//! A mark on Instruments' timeline, under Points of Interest.
//! docs/develop/unsafe-code.md lists the safe ways tried.
#![expect(unsafe_code, reason = "no crate in wide use wraps these calls")]

use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::NonNull;

/// `os_signpost_type_t`'s one for a moment, not an interval.
const EVENT: u8 = 0;
/// `OS_SIGNPOST_ID_EXCLUSIVE`, for one that matches no other.
const EXCLUSIVE_ID: u64 = 0xEEEE_B0B5_B2B2_EEEE;
/// The bundle's identifier, as `make-app.sh` writes it.
const SUBSYSTEM: &CStr = c"io.multishell.app";
const POINTS_OF_INTEREST: &CStr = c"PointsOfInterest";

// The system keeps both as offsets into this program's own log strings.
#[unsafe(link_section = "__TEXT,__oslogstring,cstring_literals")]
static EVENT_NAME: [u8; 5] = *b"mark\0";
#[unsafe(link_section = "__TEXT,__oslogstring,cstring_literals")]
static ONE_PUBLIC_STRING: [u8; 11] = *b"%{public}s\0";

unsafe extern "C" {
    static __dso_handle: u8;
    fn os_log_create(subsystem: *const c_char, category: *const c_char) -> *mut c_void;
    fn os_release(object: *mut c_void);
    fn os_signpost_enabled(log: *mut c_void) -> bool;
    fn _os_signpost_emit_with_name_impl(
        program: *const u8,
        log: *mut c_void,
        kind: u8,
        id: u64,
        name: *const c_char,
        format: *const c_char,
        arguments: *const u8,
        arguments_size: u32,
    );
}

/// What the compiler's `__builtin_os_log_format` writes for one public string: that some argument
/// is no number, how many there are, then that argument's kind and size and its address.
#[repr(C, align(16))]
struct EncodedArguments([u8; 12]);

impl EncodedArguments {
    fn one_public_string(text: &CStr) -> EncodedArguments {
        let mut bytes = [0x02, 1, 0x22, 8, 0, 0, 0, 0, 0, 0, 0, 0];
        bytes[4..].copy_from_slice(&text.as_ptr().expose_provenance().to_ne_bytes());
        EncodedArguments(bytes)
    }
}

/// Let go of when dropped; the system hands back the same one for the same names.
struct PointsOfInterest(NonNull<c_void>);

impl PointsOfInterest {
    fn log() -> Option<PointsOfInterest> {
        // SAFETY: both names end in a NUL and outlive the program.
        let log = unsafe { os_log_create(SUBSYSTEM.as_ptr(), POINTS_OF_INTEREST.as_ptr()) };
        NonNull::new(log).map(PointsOfInterest)
    }

    fn is_recorded(&self) -> bool {
        // SAFETY: `self` holds a log that is not let go of yet.
        unsafe { os_signpost_enabled(self.0.as_ptr()) }
    }
}

impl Drop for PointsOfInterest {
    fn drop(&mut self) {
        // SAFETY: `os_log_create` gave this reference, and nothing uses it after.
        unsafe { os_release(self.0.as_ptr()) }
    }
}

/// Nothing where the system records none.
pub(super) fn mark_point_of_interest(name: &str) {
    let Ok(name) = CString::new(name.replace('\0', "")) else {
        return;
    };
    let Some(log) = PointsOfInterest::log().filter(PointsOfInterest::is_recorded) else {
        return;
    };
    let arguments = EncodedArguments::one_public_string(&name);
    // SAFETY: the format takes the one string `arguments` points at, and the
    // call copies it before it returns, while `name` and `log` are still held.
    unsafe {
        _os_signpost_emit_with_name_impl(
            &raw const __dso_handle,
            log.0.as_ptr(),
            EVENT,
            EXCLUSIVE_ID,
            EVENT_NAME.as_ptr().cast(),
            ONE_PUBLIC_STRING.as_ptr().cast(),
            arguments.0.as_ptr(),
            size_of_val(&arguments.0) as u32,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_of_any_length_empty_or_holding_a_nul_is_taken() {
        let long = "m".repeat(100_000);
        for name in ["click", "", "a\0b", "r\u{E9}sum\u{E9} %s %n", &long] {
            mark_point_of_interest(name);
        }
    }

    #[test]
    fn the_arguments_are_one_public_string_by_its_address() {
        let text = c"click";
        let EncodedArguments(bytes) = EncodedArguments::one_public_string(text);
        assert_eq!(bytes[..4], [0x02, 1, 0x22, 8]);
        assert_eq!(bytes[4..], text.as_ptr().addr().to_ne_bytes());
    }
}
