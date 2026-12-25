//! A key the helper names, as a press of it on a US keyboard.

use gpui::Modifiers;
use multishell_daemon::control::{ControlKey, ControlKeyModifier};
use multishell_terminal::input::{KeyInput, physical_key};

/// What Shift types on the keys that are no letter.
const SHIFTED: [(char, char); 21] = [
    ('1', '!'),
    ('2', '@'),
    ('3', '#'),
    ('4', '$'),
    ('5', '%'),
    ('6', '^'),
    ('7', '&'),
    ('8', '*'),
    ('9', '('),
    ('0', ')'),
    ('-', '_'),
    ('=', '+'),
    ('[', '{'),
    (']', '}'),
    ('\\', '|'),
    (';', ':'),
    ('\'', '"'),
    (',', '<'),
    ('.', '>'),
    ('/', '?'),
    ('`', '~'),
];

/// Its text is left out under Command, and kept under Control for the encoder.
pub(super) fn named_key(key: &ControlKey) -> KeyInput {
    let holds = |modifier| key.modifiers.contains(&modifier);
    let modifiers = Modifiers {
        control: holds(ControlKeyModifier::Control),
        alt: holds(ControlKeyModifier::Option),
        shift: holds(ControlKeyModifier::Shift),
        platform: holds(ControlKeyModifier::Command),
        function: false,
    };
    let (physical, unshifted) = physical_key::from_gpui_name(&key.key);
    let typed = unshifted
        .filter(|_| !modifiers.platform)
        .map(|character| match modifiers.shift {
            true => shifted(character),
            false => character,
        });
    KeyInput {
        key: physical,
        modifiers,
        text: typed.map(String::from),
        unshifted,
        is_caps_locked: false,
        is_right_option: false,
        is_alt_remapped: false,
    }
}

fn shifted(character: char) -> char {
    SHIFTED
        .iter()
        .find(|(unshifted, _)| *unshifted == character)
        .map_or(character.to_ascii_uppercase(), |(_, shifted)| *shifted)
}

#[cfg(test)]
mod tests {
    use libghostty_vt::key::Key;

    use super::*;

    #[test]
    fn every_key_the_helper_names_is_one_the_encoder_knows() {
        let characters = "abcdefghijklmnopqrstuvwxyz0123456789-=[];',./`\\".chars();
        let words = characters.map(String::from);
        for word in words.chain(ControlKey::NAMES.map(str::to_owned)) {
            let key = ControlKey::parse(&word).unwrap();
            assert_ne!(named_key(&key).key, Key::Unidentified, "{word}");
        }
    }

    #[test]
    fn a_key_types_what_a_us_keyboard_does_under_its_modifiers() {
        let text = |word| named_key(&ControlKey::parse(word).unwrap()).text;
        assert_eq!(text("a").as_deref(), Some("a"));
        assert_eq!(text("A").as_deref(), Some("A"));
        assert_eq!(text("shift-1").as_deref(), Some("!"));
        assert_eq!(text("shift-space").as_deref(), Some(" "));
        assert_eq!(text("alt-b").as_deref(), Some("b"));
        assert_eq!(text("ctrl-c").as_deref(), Some("c"));
        assert_eq!(text("ctrl-shift-2").as_deref(), Some("@"));
        assert_eq!(text("cmd-v"), None);
        assert_eq!(text("enter"), None);
    }
}
