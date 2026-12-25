//! Text typed through the platform's input handler, which composes accents
//! and input-method text; a commit goes out as a key carrying the text.

use libghostty_vt::key::Key;

use super::KeyInput;
use super::key_input::types_text;

/// Only a key that types text with no Control, Command, Fn or meta Alt is
/// composed. A held key repeats, as Ghostty turns press-and-hold off.
pub fn is_left_to_input_handler(input: &KeyInput, is_alt_meta: bool, is_held: bool) -> bool {
    let modifiers = input.modifiers;
    !is_held && input.text.is_some() && types_text(modifiers) && !(modifiers.alt && is_alt_meta)
}

/// AppKit goes between the app's windows on Cmd+` and Shift+Cmd+`, and opens
/// Emoji & Symbols on Ctrl+Cmd+Space, once no view has taken the key.
pub fn is_left_to_macos(input: &KeyInput) -> bool {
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
            key: Key::Unidentified,
            modifiers: gpui::Modifiers::default(),
            text: Some(text.to_owned()),
            unshifted: None,
            is_caps_locked: false,
            is_right_option: false,
            is_alt_remapped: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use gpui::Keystroke;

    use super::*;
    use crate::input::key_input;

    fn parsed(source: &'static str) -> KeyInput {
        key_input(&Keystroke::parse(source).unwrap()).unwrap()
    }

    #[test]
    fn a_typed_letter_or_a_dead_key_is_composed_by_the_input_handler() {
        assert!(is_left_to_input_handler(&parsed("a->a"), false, false));
        assert!(is_left_to_input_handler(
            &parsed("shift-a->A"),
            false,
            false
        ));
        assert!(is_left_to_input_handler(&parsed("alt-e->´"), false, false));
    }

    #[test]
    fn control_command_and_meta_keys_are_encoded_at_once() {
        assert!(!is_left_to_input_handler(&parsed("ctrl-c"), false, false));
        assert!(!is_left_to_input_handler(&parsed("cmd-a->a"), false, false));
        assert!(!is_left_to_input_handler(&parsed("alt-b->∫"), true, false));
        assert!(!is_left_to_input_handler(&parsed("up"), false, false));
        assert!(!is_left_to_input_handler(&parsed("enter"), false, false));
    }

    #[test]
    fn a_held_letter_repeats_rather_than_opening_the_accent_picker() {
        assert!(!is_left_to_input_handler(&parsed("j->j"), false, true));
    }

    #[test]
    fn committed_text_keeps_the_key_it_came_with() {
        let key = committed_key(Some(parsed("shift-a->A")), "A");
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
