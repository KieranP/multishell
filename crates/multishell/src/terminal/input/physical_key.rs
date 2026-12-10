use libghostty_vt::key::Key;

pub(crate) const LETTERS: [Key; 26] = [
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

pub(crate) const DIGITS: [Key; 10] = [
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

pub(crate) const FUNCTION_KEYS: [Key; 25] = [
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

pub(crate) const PUNCTUATION: [(char, Key); 11] = [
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
const NAMED: [(&str, Key); 17] = [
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
];

/// The key GPUI names `name`, with the character it types unshifted, if any.
pub(crate) fn from_gpui_name(name: &str) -> (Key, Option<char>) {
    if let Some((_, key)) = NAMED.iter().find(|(candidate, _)| *candidate == name) {
        let typed = (*key == Key::Space).then_some(' ');
        return (*key, typed);
    }
    if let Some(number) = name.strip_prefix('f').and_then(|n| n.parse::<usize>().ok())
        && let Some(key) = number.checked_sub(1).and_then(|i| FUNCTION_KEYS.get(i))
    {
        return (*key, None);
    }
    let mut chars = name.chars();
    let (Some(character), None) = (chars.next(), chars.next()) else {
        return (Key::Unidentified, None);
    };
    let lower = character.to_ascii_lowercase();
    let key = if lower.is_ascii_lowercase() {
        LETTERS[usize::from(lower as u8 - b'a')]
    } else if let Some(digit) = lower.to_digit(10) {
        DIGITS[digit as usize]
    } else {
        PUNCTUATION
            .iter()
            .find(|(typed, _)| *typed == lower)
            .map_or(Key::Unidentified, |(_, key)| *key)
    };
    (key, Some(lower))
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
    }

    #[test]
    fn a_character_of_another_layout_is_unidentified_but_still_typed() {
        assert_eq!(from_gpui_name("é"), (Key::Unidentified, Some('é')));
    }
}
