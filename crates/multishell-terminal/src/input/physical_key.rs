use libghostty_vt::key::Key;
use multishell_platform::only_character;

const LETTERS: [Key; 26] = [
    Key::A,
    Key::B,
    Key::C,
    Key::D,
    Key::E,
    Key::F,
    Key::G,
    Key::H,
    Key::I,
    Key::J,
    Key::K,
    Key::L,
    Key::M,
    Key::N,
    Key::O,
    Key::P,
    Key::Q,
    Key::R,
    Key::S,
    Key::T,
    Key::U,
    Key::V,
    Key::W,
    Key::X,
    Key::Y,
    Key::Z,
];

const DIGITS: [Key; 10] = [
    Key::Digit0,
    Key::Digit1,
    Key::Digit2,
    Key::Digit3,
    Key::Digit4,
    Key::Digit5,
    Key::Digit6,
    Key::Digit7,
    Key::Digit8,
    Key::Digit9,
];

const FUNCTION_KEYS: [Key; 25] = [
    Key::F1,
    Key::F2,
    Key::F3,
    Key::F4,
    Key::F5,
    Key::F6,
    Key::F7,
    Key::F8,
    Key::F9,
    Key::F10,
    Key::F11,
    Key::F12,
    Key::F13,
    Key::F14,
    Key::F15,
    Key::F16,
    Key::F17,
    Key::F18,
    Key::F19,
    Key::F20,
    Key::F21,
    Key::F22,
    Key::F23,
    Key::F24,
    Key::F25,
];

const PUNCTUATION: [(char, Key); 11] = [
    ('`', Key::Backquote),
    ('\\', Key::Backslash),
    ('[', Key::BracketLeft),
    (']', Key::BracketRight),
    (',', Key::Comma),
    ('=', Key::Equal),
    ('-', Key::Minus),
    ('.', Key::Period),
    ('\'', Key::Quote),
    (';', Key::Semicolon),
    ('/', Key::Slash),
];

/// GPUI's names for keys that type no character, on both platforms.
const NAMED: [(&str, Key); 20] = [
    ("backspace", Key::Backspace),
    ("delete", Key::Delete),
    ("down", Key::ArrowDown),
    ("end", Key::End),
    ("enter", Key::Enter),
    ("escape", Key::Escape),
    ("home", Key::Home),
    ("insert", Key::Insert),
    ("left", Key::ArrowLeft),
    ("pagedown", Key::PageDown),
    ("pageup", Key::PageUp),
    ("right", Key::ArrowRight),
    ("space", Key::Space),
    ("tab", Key::Tab),
    ("up", Key::ArrowUp),
    ("menu", Key::ContextMenu),
    ("help", Key::Help),
    ("print", Key::PrintScreen),
    ("pause", Key::Pause),
    ("scroll_lock", Key::ScrollLock),
];

/// The key GPUI names `name`, with the character it types unshifted, if any.
pub fn from_gpui_name(name: &str) -> (Key, Option<char>) {
    if let Some((_, key)) = NAMED.iter().find(|(candidate, _)| *candidate == name) {
        let typed = (*key == Key::Space).then_some(' ');
        return (*key, typed);
    }
    if let Some(number) = name.strip_prefix('f').and_then(|n| n.parse::<usize>().ok())
        && let Some(key) = number.checked_sub(1).and_then(|i| FUNCTION_KEYS.get(i))
    {
        return (*key, None);
    }
    let Some(character) = only_character(name) else {
        return (Key::Unidentified, None);
    };
    let lower = character.to_ascii_lowercase();
    let key = if lower.is_ascii_lowercase() {
        LETTERS.get(usize::from(lower as u8 - b'a'))
    } else if let Some(digit) = lower.to_digit(10) {
        DIGITS.get(digit as usize)
    } else {
        let mut punctuation = PUNCTUATION.iter();
        let named = punctuation.find(|(typed, _)| *typed == lower);
        named.map(|(_, key)| key)
    };
    (key.copied().unwrap_or(Key::Unidentified), Some(lower))
}

/// The key W3C calls `name`, spelled its way or in snake case: `ArrowUp`,
/// `arrow_up`. libghostty's own names are W3C's, all but the letters'.
pub(crate) fn from_w3c_name(name: &str) -> Option<Key> {
    let plain = |name: &str| name.replace('_', "").to_ascii_lowercase();
    let wanted = plain(name);
    let letter = wanted.strip_prefix("key").filter(|it| it.len() == 1);
    let wanted = letter.unwrap_or(&wanted);
    (letter.is_some() || wanted.len() > 1)
        .then(|| {
            (1_i32..)
                .map_while(|number| Key::try_from(number).ok())
                .find(|key| plain(&format!("{key:?}")) == wanted)
        })
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_digits_and_punctuation_carry_the_character_they_type() {
        assert_eq!(from_gpui_name("a"), (Key::A, Some('a')));
        assert_eq!(from_gpui_name("7"), (Key::Digit7, Some('7')));
        assert_eq!(from_gpui_name("["), (Key::BracketLeft, Some('[')));
    }

    #[test]
    fn named_keys_type_nothing_but_space() {
        assert_eq!(from_gpui_name("up"), (Key::ArrowUp, None));
        assert_eq!(from_gpui_name("f12"), (Key::F12, None));
        assert_eq!(from_gpui_name("space"), (Key::Space, Some(' ')));
        assert_eq!(from_gpui_name("print"), (Key::PrintScreen, None));
        assert_eq!(from_gpui_name("pause"), (Key::Pause, None));
        assert_eq!(from_gpui_name("scroll_lock"), (Key::ScrollLock, None));
    }

    #[test]
    fn a_character_of_another_layout_is_unidentified_but_still_typed() {
        assert_eq!(from_gpui_name("é"), (Key::Unidentified, Some('é')));
    }

    #[test]
    fn a_key_is_found_by_its_w3c_name_in_either_spelling() {
        for (name, key) in [
            ("KeyZ", Key::Z),
            ("key_z", Key::Z),
            ("Digit0", Key::Digit0),
            ("page_down", Key::PageDown),
            ("F25", Key::F25),
            ("numpad_memory_add", Key::NumpadMemoryAdd),
            ("Paste", Key::Paste),
        ] {
            assert_eq!(from_w3c_name(name), Some(key), "{name}");
        }
        for name in ["z", "key_", "unidentified", "hyper"] {
            assert_eq!(from_w3c_name(name), None, "{name}");
        }
    }
}
