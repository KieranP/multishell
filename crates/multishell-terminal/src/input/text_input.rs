//! Text typed through the platform's input handler, which composes accents
//! and input-method text; a commit goes out as a key carrying the text.

use libghostty_vt::key::Key;

use super::KeyInput;
use super::key_input::types_text;

/// Only a key that types text with no Control, Command, Fn or meta Alt is
/// composed. A held key repeats, as Ghostty turns press-and-hold off.
pub fn is_left_to_input_handler(input: &KeyInput, is_alt_meta: bool, is_held: bool) -> bool {
    let modifiers = input.modifiers;
    !is_held
        && (input.text.is_some() || may_begin_character(input))
        && types_text(modifiers)
        && !(modifiers.alt && is_alt_meta)
}

/// On the Unicode Hex Input layout Option with a digit types nothing until its fourth.
fn may_begin_character(input: &KeyInput) -> bool {
    input.modifiers.alt && input.unshifted.is_some()
}

/// A key with no name that types nothing, as Eisu and Kana are on a Japanese Mac keyboard.
pub fn is_unknown_key(input: &KeyInput) -> bool {
    input.key == Key::Unidentified && input.text.is_none() && input.unshifted.is_none()
}

/// AppKit goes between the app's windows on Cmd+` and Shift+Cmd+`, opens Emoji & Symbols on
/// Ctrl+Cmd+Space and switches the input source on Eisu and Kana, once no view has taken the key.
pub fn is_left_to_macos(input: &KeyInput) -> bool {
    if cfg!(target_os = "macos") && is_unknown_key(input) {
        return true;
    }
    let modifiers = input.modifiers;
    let is_command_key = cfg!(target_os = "macos") && modifiers.platform && !modifiers.alt;
    // GPUI gives Shift+Cmd+` as the character it types, with no Shift.
    let is_backtick = input.key == Key::Backquote || input.unshifted == Some('~');
    match input.key {
        Key::Space => is_command_key && modifiers.control && !modifiers.shift,
        _ => is_backtick && is_command_key && !modifiers.control,
    }
}

/// The key the text came with, where one was let through; text an input
/// method committed on its own has no key, and the encoder writes it as it is.
pub fn committed_key(let_through: Option<KeyInput>, text: &str) -> KeyInput {
    match let_through {
        Some(key) => KeyInput {
            text: Some(text.to_owned()),
            ..key
        },
        None => KeyInput {
            text: Some(text.to_owned()),
            ..KeyInput::new(Key::Unidentified, gpui::Modifiers::default())
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::pressed;

    #[test]
    fn a_typed_letter_or_a_dead_key_is_composed_by_the_input_handler() {
        assert!(is_left_to_input_handler(&pressed("a->a"), false, false));
        assert!(is_left_to_input_handler(
            &pressed("shift-a->A"),
            false,
            false
        ));
        assert!(is_left_to_input_handler(&pressed("alt-e->´"), false, false));
    }

    #[test]
    fn a_character_key_that_types_nothing_with_option_is_left_to_the_input_handler() {
        let digit_of_a_hex_code = pressed("alt-0");
        assert_eq!(digit_of_a_hex_code.text, None);
        assert!(is_left_to_input_handler(&digit_of_a_hex_code, false, false));
        assert!(!is_left_to_input_handler(&digit_of_a_hex_code, true, false));
        assert!(!is_left_to_input_handler(&pressed("alt-up"), false, false));
        assert!(!is_left_to_input_handler(
            &pressed("alt-enter"),
            false,
            false
        ));
    }

    #[test]
    fn control_command_and_meta_keys_are_encoded_at_once() {
        assert!(!is_left_to_input_handler(&pressed("ctrl-c"), false, false));
        assert!(!is_left_to_input_handler(
            &pressed("cmd-a->a"),
            false,
            false
        ));
        assert!(!is_left_to_input_handler(&pressed("alt-b->∫"), true, false));
        assert!(!is_left_to_input_handler(&pressed("up"), false, false));
        assert!(!is_left_to_input_handler(&pressed("enter"), false, false));
    }

    #[test]
    fn a_held_letter_repeats_rather_than_opening_the_accent_picker() {
        assert!(!is_left_to_input_handler(&pressed("j->j"), false, true));
    }

    #[test]
    fn committed_text_keeps_the_key_it_came_with() {
        let key = committed_key(Some(pressed("shift-a->A")), "A");
        assert_eq!(key.key, Key::A);
        assert!(key.modifiers.shift);
        assert_eq!(key.text.as_deref(), Some("A"));
    }

    #[test]
    fn text_an_input_method_committed_alone_has_no_key() {
        let key = committed_key(None, "漢字");
        assert_eq!(key.key, Key::Unidentified);
        assert_eq!(key.modifiers, gpui::Modifiers::default());
        assert_eq!(key.text.as_deref(), Some("漢字"));
    }
}
