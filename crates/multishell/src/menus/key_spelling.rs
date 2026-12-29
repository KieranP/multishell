//! Keys between the forms GPUI and the saved shortcuts have them in.

use gpui::{Keystroke, Modifiers};
use multishell_core::model::settings::{KeyCombination, ShortcutKey, ShortcutModifiers};

pub(crate) fn held_modifiers(held: Modifiers) -> ShortcutModifiers {
    ShortcutModifiers {
        control: held.control,
        option: held.alt,
        shift: held.shift,
        command: held.platform,
    }
}

/// Keys as GPUI spells them to bind, `alt-cmd-left`. Its words for the keys
/// without a character are the ones core saves.
pub(crate) fn keystroke_text(keys: KeyCombination) -> String {
    let held = keys.modifiers;
    let mut text: String = [
        (held.control, "ctrl-"),
        (held.option, "alt-"),
        (held.shift, "shift-"),
        (held.command, "cmd-"),
    ]
    .into_iter()
    .filter_map(|(is_held, name)| is_held.then_some(name))
    .collect();
    match keys.key {
        ShortcutKey::Character(character) => text.push(character),
        ShortcutKey::Function(number) => text.push_str(&format!("f{number}")),
        key => text.extend(key.word()),
    }
    text
}

/// A typed key as the state file keeps it; `None` for a modifier alone or a
/// key no command may name.
pub(crate) fn combination_of(keystroke: &Keystroke) -> Option<KeyCombination> {
    let modifiers = held_modifiers(keystroke.modifiers);
    let word = keystroke.key.as_str();
    let key = match ShortcutKey::from_word(word) {
        Some(key) => key,
        None => {
            let mut characters = word.chars();
            match (characters.next(), characters.next()) {
                (Some(character), None) => ShortcutKey::Character(character),
                _ => {
                    let number = word.strip_prefix('f')?.parse::<u8>().ok()?;
                    ShortcutKey::Function(number)
                }
            }
        }
    };
    let combination = KeyCombination::new(key, modifiers);
    KeyCombination::from_spelling(&combination.spelled()).filter(|it| *it == combination)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_keystroke_reads_as_the_combination_the_state_file_keeps() {
        let typed = Keystroke::parse("cmd-shift-k").ok();
        let keys = typed.as_ref().and_then(combination_of);
        let expected = KeyCombination::new(
            ShortcutKey::Character('k'),
            ShortcutModifiers::COMMAND.with_shift(),
        );
        assert_eq!(keys, Some(expected));
        let tab = Keystroke::parse("ctrl-tab").ok();
        assert_eq!(
            tab.as_ref().and_then(combination_of),
            Some(KeyCombination::new(
                ShortcutKey::Tab,
                ShortcutModifiers::CONTROL
            ))
        );
        let shift_alone = Keystroke::parse("shift").ok();
        assert_eq!(shift_alone.as_ref().and_then(combination_of), None);
    }
}
