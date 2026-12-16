use gpui::Modifiers;
use libghostty_vt::key::Key;

use crate::terminal::input::{KeyInput, physical_key};

/// The key half of a Ghostty trigger: a key by its place on the keyboard, the
/// character a key types, or any key nothing else is bound to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TriggerKey {
    Physical(Key),
    Character(char),
    CatchAll,
}

/// One key of a Ghostty keybind, `super+shift+a`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyTrigger {
    pub(crate) modifiers: Modifiers,
    pub(crate) key: TriggerKey,
}

/// Names from before Ghostty 1.2 for keys it has since given W3C's.
const FORMER_KEY_NAMES: [(&str, Key); 15] = [
    ("down", Key::ArrowDown),
    ("left", Key::ArrowLeft),
    ("right", Key::ArrowRight),
    ("up", Key::ArrowUp),
    ("grave_accent", Key::Backquote),
    ("left_bracket", Key::BracketLeft),
    ("right_bracket", Key::BracketRight),
    ("left_shift", Key::ShiftLeft),
    ("right_shift", Key::ShiftRight),
    ("left_control", Key::ControlLeft),
    ("right_control", Key::ControlRight),
    ("left_alt", Key::AltLeft),
    ("right_alt", Key::AltRight),
    ("left_super", Key::MetaLeft),
    ("right_super", Key::MetaRight),
];

const CHARACTER_NAMES: [(&str, char); 12] = [
    ("plus", '+'),
    ("apostrophe", '\''),
    ("zero", '0'),
    ("one", '1'),
    ("two", '2'),
    ("three", '3'),
    ("four", '4'),
    ("five", '5'),
    ("six", '6'),
    ("seven", '7'),
    ("eight", '8'),
    ("nine", '9'),
];

impl KeyTrigger {
    pub(crate) const CATCH_ALL: Self = Self {
        modifiers: Modifiers {
            control: false,
            alt: false,
            shift: false,
            platform: false,
            function: false,
        },
        key: TriggerKey::CatchAll,
    };

    /// The keys of a sequence, `ctrl+a>n`; one key is a sequence of one.
    pub(crate) fn parse_sequence(text: &str) -> Option<Vec<Self>> {
        text.split('>').map(Self::parse).collect()
    }

    /// `None` for a modifier named twice, two keys, or a name Ghostty has not.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut modifiers = Modifiers::default();
        let mut key = None;
        let mut rest = Some(text).filter(|text| !text.is_empty());
        while let Some(text) = rest {
            let (part, after) = match text.split_once('+') {
                Some((part, after)) => (part, Some(after)),
                None => (text, None),
            };
            // A `+` with nothing before it is the plus key itself.
            rest = after.filter(|after| !after.is_empty());
            let modifier = match part {
                "shift" => &mut modifiers.shift,
                "ctrl" | "control" => &mut modifiers.control,
                "alt" | "opt" | "option" => &mut modifiers.alt,
                "super" | "cmd" | "command" => &mut modifiers.platform,
                _ if key.is_some() => return None,
                "" => {
                    key = Some(TriggerKey::Character('+'));
                    continue;
                }
                name => {
                    key = Some(Self::parse_key(name)?);
                    continue;
                }
            };
            if std::mem::replace(modifier, true) {
                return None;
            }
        }
        Some(Self {
            modifiers,
            key: key?,
        })
    }

    fn parse_key(name: &str) -> Option<TriggerKey> {
        if let Some(character) = single_char(name) {
            return (!character.is_control()).then(|| TriggerKey::Character(folded(character)));
        }
        if name == "catch_all" {
            return Some(TriggerKey::CatchAll);
        }
        let character = CHARACTER_NAMES
            .iter()
            .find(|(candidate, _)| *candidate == name);
        if let Some((_, character)) = character {
            return Some(TriggerKey::Character(*character));
        }
        let former = FORMER_KEY_NAMES
            .iter()
            .find(|(candidate, _)| *candidate == name);
        former
            .map(|(_, key)| *key)
            .or_else(|| physical_key::from_w3c_name(name))
            .or_else(|| {
                let numpad = name.strip_prefix("kp_")?;
                physical_key::from_w3c_name(&format!("numpad_{numpad}"))
            })
            .map(TriggerKey::Physical)
    }

    /// What a binding to `input` may name, the first bound one winning. Ghostty
    /// puts the key's place before what it types, with Shift and without.
    pub(crate) fn naming(input: &KeyInput) -> impl Iterator<Item = KeyTrigger> {
        let typed = input.text.as_deref().and_then(single_char);
        let keys = [
            Some(TriggerKey::Physical(input.key)),
            typed.map(|typed| TriggerKey::Character(folded(typed))),
            input.unshifted.map(TriggerKey::Character),
        ];
        let modifiers = bindable(input.modifiers);
        keys.into_iter()
            .flatten()
            .map(move |key| KeyTrigger { modifiers, key })
    }

    /// The catch-alls `input` falls to with nothing naming it.
    pub(crate) fn catching(input: &KeyInput) -> [KeyTrigger; 2] {
        let with_modifiers = KeyTrigger {
            modifiers: bindable(input.modifiers),
            ..Self::CATCH_ALL
        };
        [with_modifiers, Self::CATCH_ALL]
    }
}

/// Ghostty binds nothing to the Fn key.
fn bindable(modifiers: Modifiers) -> Modifiers {
    Modifiers {
        function: false,
        ..modifiers
    }
}

fn folded(character: char) -> char {
    let mut lowercase = character.to_lowercase();
    match (lowercase.next(), lowercase.next()) {
        (Some(folded), None) => folded,
        _ => character,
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
    use gpui::Keystroke;

    use super::*;
    use crate::terminal::input::key_input;

    fn names(trigger: &str, keystroke: &'static str) -> bool {
        let trigger = KeyTrigger::parse(trigger).unwrap();
        let input = key_input(&Keystroke::parse(keystroke).unwrap()).unwrap();
        KeyTrigger::naming(&input).any(|named| named == trigger)
    }

    fn key(trigger: &str) -> Option<TriggerKey> {
        KeyTrigger::parse(trigger).map(|trigger| trigger.key)
    }

    #[test]
    fn a_trigger_names_its_modifiers_and_key_in_any_order() {
        let trigger = KeyTrigger::parse("shift+c+super").unwrap();
        assert!(trigger.modifiers.shift && trigger.modifiers.platform);
        assert_eq!(trigger.key, TriggerKey::Character('c'));
        assert_eq!(KeyTrigger::parse("super+shift+C"), Some(trigger));
    }

    #[test]
    fn a_trigger_of_two_keys_a_modifier_twice_or_an_unknown_name_is_refused() {
        for refused in ["ctrl+a+b", "ctrl+ctrl+a", "hyper+a", "ctrl", "", "ctrl+a>"] {
            assert_eq!(KeyTrigger::parse_sequence(refused), None, "{refused}");
        }
    }

    #[test]
    fn a_name_is_a_keys_place_and_a_character_what_it_types() {
        for name in ["arrow_up", "ArrowUp", "up"] {
            assert_eq!(key(name), Some(TriggerKey::Physical(Key::ArrowUp)));
        }
        for name in ["key_a", "KeyA"] {
            assert_eq!(key(name), Some(TriggerKey::Physical(Key::A)));
        }
        assert_eq!(key("equal"), Some(TriggerKey::Physical(Key::Equal)));
        assert_eq!(key("digit_1"), Some(TriggerKey::Physical(Key::Digit1)));
        assert_eq!(key("kp_1"), Some(TriggerKey::Physical(Key::Numpad1)));
        assert_eq!(key("f12"), Some(TriggerKey::Physical(Key::F12)));
        assert_eq!(key("="), Some(TriggerKey::Character('=')));
        assert_eq!(key("one"), Some(TriggerKey::Character('1')));
        assert_eq!(key("unidentified"), None);
    }

    #[test]
    fn the_plus_key_can_be_named_or_written() {
        for plus in ["ctrl++", "ctrl+plus", "+", "+ctrl"] {
            assert_eq!(key(plus), Some(TriggerKey::Character('+')), "{plus}");
        }
    }

    #[test]
    fn a_trigger_is_named_only_with_its_own_modifiers() {
        assert!(names("super+c", "cmd-c"));
        assert!(!names("super+c", "cmd-shift-c"));
    }

    #[test]
    fn a_key_goes_by_its_place_by_what_it_types_and_by_what_it_types_unshifted() {
        assert!(names("shift+slash", "shift-/->?"));
        assert!(names("shift+?", "shift-/->?"));
        assert!(names("shift+/", "shift-/->?"));
        assert!(!names("?", "shift-/->?"));
    }
}
