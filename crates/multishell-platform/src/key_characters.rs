//! What each key types on the keyboard layout in use, which GPUI keeps to itself.

use gpui::Modifiers;

/// `None` for a key that types none or a dead key, and off the main thread,
/// the only one AppKit reads the layout on.
#[cfg(target_os = "macos")]
pub fn key_character(key_code: u16, held: Modifiers) -> Option<char> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
    use objc2_foundation::{NSPoint, NSString};

    MainThreadMarker::new()?;
    let mut flags = NSEventModifierFlags::empty();
    flags.set(NSEventModifierFlags::Command, held.platform);
    flags.set(NSEventModifierFlags::Shift, held.shift);
    let nothing_typed = NSString::new();
    let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        NSEventType::KeyDown,
        NSPoint::ZERO,
        flags,
        0.0,
        0,
        None,
        &nothing_typed,
        &nothing_typed,
        false,
        key_code,
    )?;
    let characters = event.charactersByApplyingModifiers(flags)?.to_string();
    only_character(&characters)
}

/// GPUI's Linux platforms keep the layout to themselves.
#[cfg(not(target_os = "macos"))]
pub fn key_character(_: u16, _: Modifiers) -> Option<char> {
    None
}

pub fn only_character(text: &str) -> Option<char> {
    let mut characters = text.chars();
    characters.next().filter(|_| characters.next().is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_key_has_a_character_off_the_main_thread() {
        let read = std::thread::spawn(|| key_character(0, Modifiers::none()));
        assert_eq!(read.join().unwrap(), None);
    }
}
