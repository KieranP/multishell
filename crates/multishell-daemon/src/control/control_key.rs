//! One key `multishell panes key` presses, as `ctrl-c` or `shift-tab` spell it.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ControlKeyModifier {
    #[serde(rename = "cmd")]
    Command,
    #[serde(rename = "ctrl")]
    Control,
    #[serde(rename = "alt")]
    Option,
    #[serde(rename = "shift")]
    Shift,
}

impl ControlKeyModifier {
    fn from_word(word: &str) -> Option<ControlKeyModifier> {
        match word.to_lowercase().as_str() {
            "cmd" => Some(ControlKeyModifier::Command),
            "ctrl" => Some(ControlKeyModifier::Control),
            "alt" => Some(ControlKeyModifier::Option),
            "shift" => Some(ControlKeyModifier::Shift),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlKey {
    /// One of `NAMES`, or one of `CHARACTERS`.
    pub key: String,
    pub modifiers: Vec<ControlKeyModifier>,
}

impl ControlKey {
    /// The keys with a name rather than a character.
    pub const NAMES: [&str; 26] = [
        "enter",
        "escape",
        "tab",
        "backspace",
        "delete",
        "space",
        "up",
        "down",
        "left",
        "right",
        "home",
        "end",
        "pageup",
        "pagedown",
        "f1",
        "f2",
        "f3",
        "f4",
        "f5",
        "f6",
        "f7",
        "f8",
        "f9",
        "f10",
        "f11",
        "f12",
    ];

    /// The characters a key may be: a US keyboard's unshifted ones.
    const CHARACTERS: &str = "abcdefghijklmnopqrstuvwxyz0123456789-=[];',./`\\";

    /// Decoding skips `parse`, so a request from a client other than the
    /// helper is checked with this before any key is pressed.
    pub fn is_known(&self) -> bool {
        is_known(&self.key)
    }

    /// `None` for a key or modifier this does not know, or one given twice. A
    /// capital on its own is that letter with Shift.
    pub fn parse(text: &str) -> Option<ControlKey> {
        // A dash on its own, or after one, is the minus key: `-`, `ctrl--`.
        let (held, typed) = match text.strip_suffix("--") {
            Some(held) => (Some(held), "-"),
            None if text == "-" => (None, "-"),
            None => match text.rsplit_once('-') {
                Some((held, typed)) => (Some(held), typed),
                None => (None, text),
            },
        };
        let key = typed.to_lowercase();
        if !is_known(&key) {
            return None;
        }
        let mut modifiers = Vec::new();
        for word in held.into_iter().flat_map(|held| held.split('-')) {
            let modifier = ControlKeyModifier::from_word(word)?;
            if modifiers.contains(&modifier) {
                return None;
            }
            modifiers.push(modifier);
        }
        // After a modifier the case is how it was typed, so `Ctrl-C` interrupts.
        let is_capital = typed.len() == 1 && typed != key;
        if is_capital && modifiers.is_empty() {
            modifiers.push(ControlKeyModifier::Shift);
        }
        Some(ControlKey { key, modifiers })
    }
}

fn is_known(key: &str) -> bool {
    let is_one_character = key.chars().count() == 1;
    ControlKey::NAMES.contains(&key) || (is_one_character && ControlKey::CHARACTERS.contains(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> Option<(String, Vec<ControlKeyModifier>)> {
        ControlKey::parse(text).map(|key| (key.key, key.modifiers))
    }

    #[test]
    fn a_key_is_read_with_the_modifiers_before_it() {
        use ControlKeyModifier::{Command, Control, Option, Shift};
        let key = |key: &str, modifiers: &[ControlKeyModifier]| {
            Some((key.to_owned(), modifiers.to_vec()))
        };
        assert_eq!(parsed("ctrl-c"), key("c", &[Control]));
        assert_eq!(parsed("Ctrl-C"), key("c", &[Control]));
        assert_eq!(
            parsed("cmd-alt-shift-f12"),
            key("f12", &[Command, Option, Shift])
        );
        assert_eq!(parsed("G"), key("g", &[Shift]));
        assert_eq!(parsed("Enter"), key("enter", &[]));
        assert_eq!(parsed("-"), key("-", &[]));
        assert_eq!(parsed("ctrl--"), key("-", &[Control]));
    }

    #[test]
    fn a_key_or_modifier_unknown_or_given_twice_is_none() {
        for text in [
            "",
            "--",
            "ctrl-",
            "ctrl-ctrl-c",
            "hyper-c",
            "!",
            "entre",
            "f13",
            "é",
            "-c",
            "ab",
        ] {
            assert_eq!(parsed(text), None, "{text:?}");
        }
    }
}
