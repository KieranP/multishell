use gpui::{Keystroke, Modifiers};
use libghostty_vt::key::{Key, Mods, OptionAsAlt};
use multishell_platform::NativeKey;

use super::{mac_key_code, physical_key};

/// A key as libghostty's encoder takes it, read from a GPUI keystroke.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyInput {
    pub key: Key,
    pub modifiers: Modifiers,
    pub text: Option<String>,
    pub unshifted: Option<char>,
    pub is_caps_locked: bool,
    /// The right-hand Option key is down, where the platform said so.
    pub is_right_option: bool,
    /// Alt stands for another key held, by `key-remap`, and made none of the text.
    pub is_alt_remapped: bool,
}

impl KeyInput {
    /// Typing nothing, with no lock or side of a modifier known.
    pub fn new(key: Key, modifiers: Modifiers) -> KeyInput {
        KeyInput {
            key,
            modifiers,
            text: None,
            unshifted: None,
            is_caps_locked: false,
            is_right_option: false,
            is_alt_remapped: false,
        }
    }

    pub(crate) fn mods(&self) -> Mods {
        let mut mods = ghostty_mods(self.modifiers);
        mods.set(Mods::CAPS_LOCK, self.is_caps_locked);
        mods.set(Mods::ALT_SIDE, self.modifiers.alt && self.is_right_option);
        mods
    }

    /// Whether the Option key held acts as Alt, per `macos-option-as-alt`.
    /// Off a Mac, Alt is always Alt.
    pub fn is_alt_meta(&self, option_as_alt: OptionAsAlt) -> bool {
        !cfg!(target_os = "macos")
            || match option_as_alt {
                OptionAsAlt::False => false,
                OptionAsAlt::Left => !self.is_right_option,
                OptionAsAlt::Right => self.is_right_option,
                _ => true,
            }
    }

    /// With what AppKit says of the key, where it is the one GPUI hands on. Text the
    /// input handler composes stays GPUI's, which spells a dead key's accent.
    pub fn with_native(self, native: NativeKey, option_as_alt: OptionAsAlt) -> Self {
        if !is_same_but_for_shift(native.modifiers, self.modifiers) {
            return self;
        }
        let is_alt_meta = self.modifiers.alt && self.is_alt_meta(option_as_alt);
        let is_composed = !is_alt_meta && types_text(self.modifiers);
        Self {
            key: mac_key_code::from_mac_key_code(native.code).unwrap_or(Key::Unidentified),
            modifiers: Modifiers {
                shift: native.modifiers.shift,
                ..self.modifiers
            },
            unshifted: native.unshifted,
            text: match (is_composed, is_alt_meta) {
                (true, _) => self.text,
                (false, true) => native.text_without_option,
                (false, false) => native.text,
            },
            ..self
        }
    }
}

/// Ghostty's `macos-option-as-alt` where the file does not say, by the layout's id.
pub fn option_as_alt_on_layout(id: &str) -> OptionAsAlt {
    match id {
        "com.apple.keylayout.US" | "com.apple.keylayout.USInternational" => OptionAsAlt::True,
        _ => OptionAsAlt::False,
    }
}

pub fn ghostty_mods(modifiers: Modifiers) -> Mods {
    let mut mods = Mods::empty();
    mods.set(Mods::SHIFT, modifiers.shift);
    mods.set(Mods::CTRL, modifiers.control);
    mods.set(Mods::ALT, modifiers.alt);
    mods.set(Mods::SUPER, modifiers.platform);
    mods
}

/// Control, Command and Fn each make a key type nothing.
pub fn types_text(modifiers: Modifiers) -> bool {
    !modifiers.control && !modifiers.platform && !modifiers.function
}

/// GPUI drops Shift where it gives the character Shift made, and Fn on an arrow,
/// which AppKit always marks with it.
fn is_same_but_for_shift(native: Modifiers, given: Modifiers) -> bool {
    let compared = |held: Modifiers| (held.control, held.alt, held.platform);
    compared(native) == compared(given)
}

/// `None` for a lone modifier. A control character of GPUI's is dropped, as the
/// encoder makes it from key, text and modifiers under the program's modes.
pub fn key_input(keystroke: &Keystroke) -> Option<KeyInput> {
    if MODIFIER_NAMES.contains(&keystroke.key.as_str()) {
        return None;
    }
    let (key, unshifted) = physical_key::from_gpui_name(&keystroke.key);
    let text = keystroke
        .key_char
        .clone()
        .filter(|text| !text.is_empty() && !text.chars().any(char::is_control))
        .or_else(|| text_under_control(keystroke.modifiers, unshifted));
    Some(KeyInput {
        text,
        unshifted,
        ..KeyInput::new(key, keystroke.modifiers)
    })
}

/// GPUI gives a key no text with Control held, and without it the encoder sends
/// nothing for Ctrl+I or Ctrl+Shift+B.
fn text_under_control(modifiers: Modifiers, unshifted: Option<char>) -> Option<String> {
    let character = unshifted.filter(|_| modifiers.control)?;
    Some(match modifiers.shift {
        true => character.to_uppercase().collect(),
        false => character.to_string(),
    })
}

const MODIFIER_NAMES: [&str; 5] = ["shift", "control", "alt", "platform", "function"];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::pressed;

    #[test]
    fn a_typed_letter_carries_its_text_and_unshifted_character() {
        let input = pressed("shift-a->A");
        assert_eq!(input.key, Key::A);
        assert_eq!(input.text.as_deref(), Some("A"));
        assert_eq!(input.unshifted, Some('a'));
        assert_eq!(input.mods(), Mods::SHIFT);
    }

    #[test]
    fn control_leaves_a_key_the_text_it_types_without_it() {
        for (key, text) in [
            ("ctrl-c->\u{3}", Some("c")),
            ("ctrl-i", Some("i")),
            ("ctrl-shift-b", Some("B")),
            ("ctrl-_", Some("_")),
            ("ctrl-enter", None),
            ("alt-f4", None),
        ] {
            assert_eq!(pressed(key).text.as_deref(), text, "{key}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn only_the_option_key_the_user_names_acts_as_alt() {
        let left = pressed("alt-b->∫");
        let right = KeyInput {
            is_right_option: true,
            ..left.clone()
        };
        assert!(left.is_alt_meta(OptionAsAlt::Left));
        assert!(!right.is_alt_meta(OptionAsAlt::Left));
        assert!(right.is_alt_meta(OptionAsAlt::Right));
        assert!(!left.is_alt_meta(OptionAsAlt::Right));
        assert!(right.is_alt_meta(OptionAsAlt::True));
    }

    #[test]
    fn option_is_alt_unless_told_on_the_two_us_layouts_only() {
        for (layout, expected) in [
            ("com.apple.keylayout.US", OptionAsAlt::True),
            ("com.apple.keylayout.USInternational", OptionAsAlt::True),
            ("com.apple.keylayout.USInternational-PC", OptionAsAlt::False),
            ("com.apple.keylayout.ABC", OptionAsAlt::False),
            ("", OptionAsAlt::False),
        ] {
            assert_eq!(option_as_alt_on_layout(layout), expected, "{layout}");
        }
    }

    #[test]
    fn a_modifier_pressed_alone_sends_nothing() {
        assert_eq!(key_input(&Keystroke::parse("shift").unwrap()), None);
    }
}
