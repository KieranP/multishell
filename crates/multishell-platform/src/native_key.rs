//! What AppKit says of a key that GPUI's keystroke leaves out: its place on the
//! keyboard, that Shift is held, and its text while Control or Option is.

use gpui::Modifiers;

#[cfg(any(target_os = "macos", test))]
use crate::key_characters::only_character;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyMotion {
    Down,
    Up,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NativeKey {
    /// Carbon's virtual key code.
    pub code: u16,
    pub modifiers: Modifiers,
    /// What the key types with nothing held.
    pub unshifted: Option<char>,
    /// Without the control character Control makes of it, nor any other.
    pub text: Option<String>,
    /// The same with Option lifted, for where it acts as Alt.
    pub text_without_option: Option<String>,
}

#[cfg(any(target_os = "macos", test))]
impl NativeKey {
    /// `alone` is what the key types with nothing held, `typed` the event's own
    /// text and `characters` the layout's for any modifiers.
    fn new(
        code: u16,
        modifiers: Modifiers,
        alone: Option<String>,
        typed: Option<String>,
        characters: impl Fn(Modifiers) -> Option<String>,
    ) -> Self {
        let without_option = Modifiers {
            alt: false,
            ..modifiers
        };
        let text_without_option = match modifiers.alt {
            true => characters(without_option),
            false => typed.clone(),
        };
        let unshifted = alone.as_deref().and_then(only_character);
        Self {
            code,
            modifiers,
            unshifted: unshifted.filter(|character| is_typed(*character)),
            text: with_control_lifted(typed, modifiers, &characters),
            text_without_option: with_control_lifted(
                text_without_option,
                without_option,
                &characters,
            ),
        }
    }
}

/// Ghostty's key encoder makes the control characters itself, from the key without Control.
#[cfg(any(target_os = "macos", test))]
fn with_control_lifted(
    text: Option<String>,
    modifiers: Modifiers,
    characters: impl Fn(Modifiers) -> Option<String>,
) -> Option<String> {
    let is_control = |text: &str| only_character(text).is_some_and(|it| it < ' ');
    let lifted = match text {
        Some(text) if is_control(&text) => characters(Modifiers {
            control: false,
            ..modifiers
        }),
        text => text,
    };
    lifted.filter(|text| !text.is_empty() && text.chars().all(is_typed))
}

/// AppKit spells a function key as a character of this private range.
#[cfg(any(target_os = "macos", test))]
fn is_typed(character: char) -> bool {
    !character.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&character)
}

/// Read while GPUI hands on the event, which AppKit still has as its current one.
#[cfg(all(target_os = "macos", not(feature = "test-support")))]
pub fn native_key(motion: KeyMotion) -> Option<NativeKey> {
    use objc2_app_kit::{NSEventModifierFlags, NSEventType};

    let wanted = match motion {
        KeyMotion::Down => NSEventType::KeyDown,
        KeyMotion::Up => NSEventType::KeyUp,
    };
    let event = crate::shared_application::current_event_of(&[wanted])?;
    let held = event.modifierFlags();
    let modifiers = Modifiers {
        control: held.contains(NSEventModifierFlags::Control),
        alt: held.contains(NSEventModifierFlags::Option),
        shift: held.contains(NSEventModifierFlags::Shift),
        platform: held.contains(NSEventModifierFlags::Command),
        function: held.contains(NSEventModifierFlags::Function),
    };
    let typed_with = |flags| {
        let text = event.charactersByApplyingModifiers(flags)?;
        Some(text.to_string())
    };
    let characters = |modifiers: Modifiers| {
        let mut flags = held & NSEventModifierFlags::CapsLock;
        flags.set(NSEventModifierFlags::Control, modifiers.control);
        flags.set(NSEventModifierFlags::Option, modifiers.alt);
        flags.set(NSEventModifierFlags::Shift, modifiers.shift);
        flags.set(NSEventModifierFlags::Command, modifiers.platform);
        typed_with(flags)
    };
    Some(NativeKey::new(
        event.keyCode(),
        modifiers,
        typed_with(NSEventModifierFlags::empty()),
        event.characters().map(|text| text.to_string()),
        characters,
    ))
}

/// GPUI's Linux platforms keep the key to themselves.
#[cfg(all(not(target_os = "macos"), not(feature = "test-support")))]
pub fn native_key(_: KeyMotion) -> Option<NativeKey> {
    None
}

#[cfg(feature = "test-support")]
thread_local! {
    static HELD_KEY: std::cell::RefCell<Option<NativeKey>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(feature = "test-support")]
pub fn native_key(_: KeyMotion) -> Option<NativeKey> {
    HELD_KEY.with_borrow(Clone::clone)
}

/// As AppKit has the key on the U.S. layout, `None` for GPUI's keystroke alone.
#[cfg(all(target_os = "macos", feature = "test-support"))]
pub fn hold_native_key_for_test(key: Option<(u16, Modifiers)>) {
    let key = key.map(|(code, modifiers)| us_key_for_test(code, modifiers));
    HELD_KEY.set(key);
}

/// Read off a Mac with `charactersByApplyingModifiers:`: alone, with Shift,
/// Control, Option, and Option and Shift.
#[cfg(any(test, all(target_os = "macos", feature = "test-support")))]
const US_KEYS: [(u16, [&str; 5]); 15] = [
    (11, ["b", "B", "\u{2}", "∫", "ı"]),
    (19, ["2", "@", "2", "™", "€"]),
    (27, ["-", "_", "\u{1F}", "–", "—"]),
    (33, ["[", "{", "\u{1B}", "“", "”"]),
    (34, ["i", "I", "\t", "ˆ", "ˆ"]),
    (46, ["m", "M", "\r", "µ", "Â"]),
    (50, ["`", "~", "`", "`", "`"]),
    (76, ["\u{3}"; 5]),
    (83, ["1"; 5]),
    (36, ["\r"; 5]),
    (123, ["\u{1C}"; 5]),
    (126, ["\u{1E}"; 5]),
    (18, ["1", "!", "1", "¡", "⁄"]),
    (102, ["\u{10}"; 5]),
    (104, ["\u{10}"; 5]),
];

// Test code alone calls this, so a key the table lacks fails the test.
#[cfg(any(test, all(target_os = "macos", feature = "test-support")))]
#[expect(clippy::unwrap_used, reason = "only tests call it")]
fn us_key_for_test(code: u16, modifiers: Modifiers) -> NativeKey {
    let (_, typed) = US_KEYS.iter().find(|(key, _)| *key == code).unwrap();
    let characters = |held: Modifiers| {
        let column = match held {
            Modifiers { control: true, .. } => 2,
            Modifiers { platform: true, .. } => 0,
            Modifiers { alt, shift, .. } => usize::from(alt) * 3 + usize::from(shift),
        };
        typed.get(column).map(|it| (*it).to_owned())
    };
    NativeKey::new(
        code,
        modifiers,
        characters(Modifiers::none()),
        characters(modifiers),
        characters,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTROL_SHIFT: Modifiers = Modifiers {
        control: true,
        shift: true,
        alt: false,
        platform: false,
        function: false,
    };

    #[test]
    fn a_key_with_control_keeps_the_text_it_types_without() {
        for (code, modifiers, text) in [
            (27, CONTROL_SHIFT, "_"),
            (33, Modifiers::control(), "["),
            (34, Modifiers::control(), "i"),
            (11, CONTROL_SHIFT, "B"),
            (19, Modifiers::control(), "2"),
        ] {
            let key = us_key_for_test(code, modifiers);
            assert_eq!(key.text.as_deref(), Some(text), "{code}");
        }
    }

    #[test]
    fn a_key_with_option_also_says_what_it_types_without() {
        let held = Modifiers {
            alt: true,
            ..Modifiers::shift()
        };
        let key = us_key_for_test(11, held);
        assert_eq!(key.text.as_deref(), Some("ı"));
        assert_eq!(key.text_without_option.as_deref(), Some("B"));
        assert_eq!(key.unshifted, Some('b'));
    }

    #[test]
    fn a_key_that_types_nothing_has_no_text() {
        let raw = || Some("\u{1E}".to_owned());
        let typed = Some("\u{F700}".to_owned());
        let up = NativeKey::new(126, Modifiers::none(), raw(), typed, |_| raw());
        assert_eq!((up.text, up.unshifted), (None, None));
        let enter = us_key_for_test(76, Modifiers::control());
        assert_eq!((enter.text, enter.unshifted), (None, None));
    }
}
