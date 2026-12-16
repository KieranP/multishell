//! Which of two like modifier keys moved, which GPUI's event leaves out.

/// Which of a keyboard's two Shift, Control, Option or Command keys moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeySide {
    Left,
    #[cfg_attr(
        not(any(target_os = "macos", test)),
        expect(dead_code, reason = "GPUI's Linux platforms never say the side")
    )]
    Right,
}

/// Read while GPUI hands on the event, which AppKit still has as its current one.
#[cfg(target_os = "macos")]
pub(crate) fn moved_modifier_side() -> KeySide {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSEventType};

    let moved = MainThreadMarker::new()
        .and_then(|main_thread| NSApplication::sharedApplication(main_thread).currentEvent())
        .filter(|event| event.r#type() == NSEventType::FlagsChanged);
    match moved {
        Some(event) if RIGHT_HAND_KEY_CODES.contains(&event.keyCode()) => KeySide::Right,
        _ => KeySide::Left,
    }
}

/// GPUI's Linux platforms keep the key to themselves.
#[cfg(not(target_os = "macos"))]
pub(crate) fn moved_modifier_side() -> KeySide {
    KeySide::Left
}

/// Carbon's `kVK_RightCommand`, `RightShift`, `RightOption` and `RightControl`.
#[cfg(target_os = "macos")]
const RIGHT_HAND_KEY_CODES: [u16; 4] = [0x36, 0x3C, 0x3D, 0x3E];
