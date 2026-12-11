use gpui::{Keystroke, Modifiers};
use libghostty_vt::key::{Key, Mods, OptionAsAlt};

use super::physical_key;

/// A key as libghostty's encoder takes it, read from a GPUI keystroke.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct KeyInput {
    pub(crate) key: Key,
    pub(crate) modifiers: Modifiers,
    pub(crate) text: Option<String>,
    pub(crate) unshifted: Option<char>,
}

impl KeyInput {
    pub(crate) fn mods(&self) -> Mods {
        ghostty_mods(self.modifiers)
    }
}

pub(crate) fn ghostty_mods(modifiers: Modifiers) -> Mods {
    let mut mods = Mods::empty();
    mods.set(Mods::SHIFT, modifiers.shift);
    mods.set(Mods::CTRL, modifiers.control);
    mods.set(Mods::ALT, modifiers.alt);
    mods.set(Mods::SUPER, modifiers.platform);
    mods
}

/// Whether the Option key acts as Alt, per `macos-option-as-alt`; either side
/// counts, as GPUI does not say which is held. Off a Mac, Alt is always Alt.
pub(crate) fn is_alt_meta(option_as_alt: OptionAsAlt) -> bool {
    !cfg!(target_os = "macos") || option_as_alt != OptionAsAlt::False
}

/// `None` for a lone modifier. GPUI's control characters are dropped, as the
/// encoder makes them from key and modifiers under the program's modes.
pub(crate) fn key_input(keystroke: &Keystroke) -> Option<KeyInput> {
    if MODIFIER_NAMES.contains(&keystroke.key.as_str()) {
        return None;
    }
    let (key, unshifted) = physical_key::from_gpui_name(&keystroke.key);
    let text = keystroke
        .key_char
        .clone()
        .filter(|text| !text.is_empty() && !text.chars().any(char::is_control));
    Some(KeyInput {
        key,
        modifiers: keystroke.modifiers,
        text,
        unshifted,
    })
}

const MODIFIER_NAMES: [&str; 5] = ["shift", "control", "alt", "platform", "function"];

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(source: &'static str) -> Option<KeyInput> {
        key_input(&Keystroke::parse(source).unwrap())
    }

    #[test]
    fn a_typed_letter_carries_its_text_and_unshifted_character() {
        let input = parsed("shift-a->A").unwrap();
        assert_eq!(input.key, Key::A);
        assert_eq!(input.text.as_deref(), Some("A"));
        assert_eq!(input.unshifted, Some('a'));
        assert_eq!(input.mods(), Mods::SHIFT);
    }

    #[test]
    fn a_control_character_from_the_platform_is_left_to_the_encoder() {
        let input = parsed("ctrl-c->\u{3}").unwrap();
        assert_eq!(input.text, None);
        assert_eq!(input.mods(), Mods::CTRL);
    }

    #[test]
    fn a_modifier_pressed_alone_sends_nothing() {
        assert_eq!(parsed("shift"), None);
    }
}
