use gpui::Modifiers;
use libghostty_vt::key::Key;

use crate::terminal::input::physical_key::{DIGITS, FUNCTION_KEYS, LETTERS};

/// The key half of a Ghostty trigger: a key by its place on the keyboard, or
/// the character a key types unshifted on the current layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TriggerKey {
    Physical(Key),
    Character(char),
}

/// A Ghostty keybind trigger, `super+shift+a`, of one key and no sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyTrigger {
    pub(crate) modifiers: Modifiers,
    pub(crate) key: TriggerKey,
}

const NAMED_KEYS: [(&str, Key); 24] = [
    ("arrow_down", Key::ArrowDown),
    ("arrow_left", Key::ArrowLeft),
    ("arrow_right", Key::ArrowRight),
    ("arrow_up", Key::ArrowUp),
    ("down", Key::ArrowDown),
    ("left", Key::ArrowLeft),
    ("right", Key::ArrowRight),
    ("up", Key::ArrowUp),
    ("backspace", Key::Backspace),
    ("delete", Key::Delete),
    ("end", Key::End),
    ("enter", Key::Enter),
    ("escape", Key::Escape),
    ("home", Key::Home),
    ("insert", Key::Insert),
    ("page_down", Key::PageDown),
    ("page_up", Key::PageUp),
    ("space", Key::Space),
    ("tab", Key::Tab),
    ("numpad_add", Key::NumpadAdd),
    ("numpad_subtract", Key::NumpadSubtract),
    ("numpad_multiply", Key::NumpadMultiply),
    ("numpad_divide", Key::NumpadDivide),
    ("numpad_enter", Key::NumpadEnter),
];

const PUNCTUATION_NAMES: [(&str, char); 13] = [
    ("backquote", '`'),
    ("grave_accent", '`'),
    ("backslash", '\\'),
    ("bracket_left", '['),
    ("bracket_right", ']'),
    ("comma", ','),
    ("equal", '='),
    ("minus", '-'),
    ("period", '.'),
    ("quote", '\''),
    ("semicolon", ';'),
    ("slash", '/'),
    ("plus", '+'),
];

const DIGIT_WORDS: [&str; 10] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
];

impl KeyTrigger {
    /// `None` for a sequence (`a>b`) or an unknown modifier or key name.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        if text.contains('>') {
            return None;
        }
        let (modifier_text, key_text) = match text.rsplit_once('+') {
            // `ctrl++` names the plus key itself.
            Some((before, "")) if before.ends_with('+') => (&before[..before.len() - 1], "+"),
            Some((before, key)) => (before, key),
            None => ("", text),
        };
        let mut modifiers = Modifiers::default();
        for name in modifier_text.split('+').filter(|name| !name.is_empty()) {
            match name {
                "shift" => modifiers.shift = true,
                "ctrl" | "control" => modifiers.control = true,
                "alt" | "opt" | "option" => modifiers.alt = true,
                "super" | "cmd" | "command" => modifiers.platform = true,
                _ => return None,
            }
        }
        Some(Self {
            modifiers,
            key: Self::parse_key(key_text)?,
        })
    }

    fn parse_key(name: &str) -> Option<TriggerKey> {
        if let Some((_, key)) = NAMED_KEYS.iter().find(|(candidate, _)| *candidate == name) {
            return Some(TriggerKey::Physical(*key));
        }
        if let Some((_, typed)) = PUNCTUATION_NAMES
            .iter()
            .find(|(candidate, _)| *candidate == name)
        {
            return Some(TriggerKey::Character(*typed));
        }
        if let Some(digit) = DIGIT_WORDS.iter().position(|word| *word == name) {
            return Some(TriggerKey::Character(char::from(b'0' + digit as u8)));
        }
        if let Some(letter) = name.strip_prefix("key_").and_then(single_char) {
            let index = letter.to_ascii_lowercase() as usize;
            return LETTERS
                .get(index.checked_sub(usize::from(b'a'))?)
                .map(|key| TriggerKey::Physical(*key));
        }
        if let Some(digit) = name.strip_prefix("digit_").and_then(single_char) {
            return DIGITS
                .get(digit.to_digit(10)? as usize)
                .map(|key| TriggerKey::Physical(*key));
        }
        if let Some(number) = name.strip_prefix('f').and_then(|n| n.parse::<usize>().ok()) {
            return FUNCTION_KEYS
                .get(number.checked_sub(1)?)
                .map(|key| TriggerKey::Physical(*key));
        }
        let character = single_char(name)?;
        (!character.is_control()).then(|| TriggerKey::Character(character.to_ascii_lowercase()))
    }

    pub(crate) fn matches(&self, modifiers: Modifiers, key: Key, typed: Option<char>) -> bool {
        let same_modifiers = self.modifiers.shift == modifiers.shift
            && self.modifiers.control == modifiers.control
            && self.modifiers.alt == modifiers.alt
            && self.modifiers.platform == modifiers.platform;
        same_modifiers
            && match self.key {
                TriggerKey::Physical(physical) => physical == key,
                TriggerKey::Character(character) => Some(character) == typed,
            }
    }
}

fn single_char(text: &str) -> Option<char> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(character), None) => Some(character),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modifiers(platform: bool, shift: bool) -> Modifiers {
        Modifiers {
            platform,
            shift,
            ..Modifiers::default()
        }
    }

    #[test]
    fn a_trigger_names_its_modifiers_in_any_order_before_the_key() {
        let trigger = KeyTrigger::parse("shift+super+c").unwrap();
        assert_eq!(trigger.modifiers, modifiers(true, true));
        assert_eq!(trigger.key, TriggerKey::Character('c'));
    }

    #[test]
    fn named_keys_are_physical_and_punctuation_names_are_characters() {
        assert_eq!(
            KeyTrigger::parse("super+arrow_up").unwrap().key,
            TriggerKey::Physical(Key::ArrowUp)
        );
        assert_eq!(
            KeyTrigger::parse("ctrl+bracket_left").unwrap().key,
            TriggerKey::Character('[')
        );
        assert_eq!(
            KeyTrigger::parse("key_a").unwrap().key,
            TriggerKey::Physical(Key::A)
        );
    }

    #[test]
    fn the_plus_key_can_be_named_or_written() {
        assert_eq!(
            KeyTrigger::parse("ctrl++").unwrap().key,
            TriggerKey::Character('+')
        );
        assert_eq!(
            KeyTrigger::parse("ctrl+plus").unwrap().key,
            TriggerKey::Character('+')
        );
    }

    #[test]
    fn a_sequence_or_an_unknown_modifier_is_refused() {
        assert_eq!(KeyTrigger::parse("ctrl+a>n"), None);
        assert_eq!(KeyTrigger::parse("hyper+a"), None);
    }

    #[test]
    fn a_trigger_matches_only_its_own_modifiers() {
        let trigger = KeyTrigger::parse("super+c").unwrap();
        assert!(trigger.matches(modifiers(true, false), Key::C, Some('c')));
        assert!(!trigger.matches(modifiers(true, true), Key::C, Some('c')));
    }

    #[test]
    fn a_character_trigger_follows_the_layout_and_a_physical_one_the_key() {
        let character = KeyTrigger::parse("super+z").unwrap();
        let physical = KeyTrigger::parse("super+key_z").unwrap();
        assert!(character.matches(modifiers(true, false), Key::Y, Some('z')));
        assert!(!physical.matches(modifiers(true, false), Key::Y, Some('z')));
    }
}
