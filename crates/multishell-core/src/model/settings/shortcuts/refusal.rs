use super::command::ShortcutCommand;
use super::key_combination::{KeyCombination, ShortcutKey, ShortcutModifiers};
use super::reserved::ReservedShortcut;

/// Why keys cannot be a command's, said under the row while it records.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShortcutRefusal {
    /// ⌘ with an arrow or Delete, or ⌃⇧ with a sideways arrow, moves, selects
    /// or deletes to a line's or a text's ends in every text field.
    EditsText,
    /// A fixed command, Copy or Undo say, holds the keys and cannot let them go.
    HeldByFixed(ShortcutCommand),
    /// No ⌘, ⌃ or ⌥, and not an F-key: every text field would lose the key.
    NeedsModifier,
    /// ⌥ with an arrow, Delete, Return, Tab or a page key moves, deletes or
    /// breaks a line in every text field.
    OptionEditsText,
    /// ⌥ and a character types a character on many layouts, ⌥L being @ on a
    /// German one, in every text field.
    OptionTypesCharacter,
    /// A key a pane's program needs, or one the pane types before the menus see it.
    ProgramKey(KeyCombination),
    Reserved(ReservedShortcut),
}

/// Interrupt, end of input, suspend, quit and Escape, which a pane's program
/// needs, and ⌃/, which the pane types as ⌃_ before any menu sees it.
const PROGRAM_CHARACTERS: [char; 6] = ['c', 'd', 'z', '\\', '[', '/'];

/// Keys a text field moves or deletes by with ⌘, Shift also selecting.
const COMMAND_EDITING_KEYS: [ShortcutKey; 5] = [
    ShortcutKey::LeftArrow,
    ShortcutKey::RightArrow,
    ShortcutKey::UpArrow,
    ShortcutKey::DownArrow,
    ShortcutKey::Backspace,
];

/// ⌃⇧← and ⌃⇧→ select to a line's ends, ⌃← and ⌃→ being Spaces'.
const CONTROL_EDITING_KEYS: [ShortcutKey; 2] = [ShortcutKey::LeftArrow, ShortcutKey::RightArrow];

/// Keys a text field moves, deletes or breaks a line by with ⌥; it does
/// nothing with ⌥Home or ⌥End.
const OPTION_EDITING_KEYS: [ShortcutKey; 10] = [
    ShortcutKey::LeftArrow,
    ShortcutKey::RightArrow,
    ShortcutKey::UpArrow,
    ShortcutKey::DownArrow,
    ShortcutKey::Backspace,
    ShortcutKey::ForwardDelete,
    ShortcutKey::Return,
    ShortcutKey::Tab,
    ShortcutKey::PageUp,
    ShortcutKey::PageDown,
];

impl KeyCombination {
    /// Why no command may have these keys, whoever holds them; `None` where
    /// one may. Docs/design/shortcuts.md has the rules.
    pub fn refusal(&self) -> Option<ShortcutRefusal> {
        let modifiers = self.modifiers;
        if !modifiers.command
            && !modifiers.control
            && let Some(refusal) = self.refusal_without_command()
        {
            return Some(refusal);
        }
        if self.is_text_editing() {
            return Some(ShortcutRefusal::EditsText);
        }
        if let Some(reserved) = ReservedShortcut::holding(*self) {
            return Some(ShortcutRefusal::Reserved(reserved));
        }
        let program_key = modifiers == ShortcutModifiers::CONTROL
            && matches!(self.key, ShortcutKey::Character(it) if PROGRAM_CHARACTERS.contains(&it));
        // The pane types ⌃↩ with any other modifier before any menu sees it.
        let control_return = self.key == ShortcutKey::Return && modifiers.control;
        (program_key || control_return).then_some(ShortcutRefusal::ProgramKey(*self))
    }

    /// Without ⌘ or ⌃ every text field sees the key first, F-keys aside.
    fn refusal_without_command(&self) -> Option<ShortcutRefusal> {
        if matches!(self.key, ShortcutKey::Function(_)) {
            return None;
        }
        if !self.modifiers.option {
            return Some(ShortcutRefusal::NeedsModifier);
        }
        if matches!(self.key, ShortcutKey::Character(_) | ShortcutKey::Space) {
            return Some(ShortcutRefusal::OptionTypesCharacter);
        }
        OPTION_EDITING_KEYS
            .contains(&self.key)
            .then_some(ShortcutRefusal::OptionEditsText)
    }

    fn is_text_editing(&self) -> bool {
        let command = ShortcutModifiers::COMMAND;
        let by_command = self.modifiers == command || self.modifiers == command.with_shift();
        let by_control = self.modifiers == ShortcutModifiers::CONTROL.with_shift();
        (by_command && COMMAND_EDITING_KEYS.contains(&self.key))
            || (by_control && CONTROL_EDITING_KEYS.contains(&self.key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: ShortcutModifiers = ShortcutModifiers::NONE;

    fn refusal(key: ShortcutKey, modifiers: ShortcutModifiers) -> Option<ShortcutRefusal> {
        KeyCombination::new(key, modifiers).refusal()
    }

    #[test]
    fn a_key_without_command_control_or_option_is_refused_unless_it_is_an_f_key() {
        let q = ShortcutKey::Character('q');
        assert_eq!(refusal(q, NONE), Some(ShortcutRefusal::NeedsModifier));
        assert_eq!(
            refusal(q, NONE.with_shift()),
            Some(ShortcutRefusal::NeedsModifier)
        );
        assert_eq!(refusal(ShortcutKey::Function(6), NONE), None);
    }

    #[test]
    fn option_with_a_character_types_one_and_with_an_editing_key_edits() {
        let option = NONE.with_option();
        assert_eq!(
            refusal(ShortcutKey::Character('l'), option),
            Some(ShortcutRefusal::OptionTypesCharacter)
        );
        assert_eq!(
            refusal(ShortcutKey::Space, option),
            Some(ShortcutRefusal::OptionTypesCharacter)
        );
        assert_eq!(
            refusal(ShortcutKey::LeftArrow, option),
            Some(ShortcutRefusal::OptionEditsText)
        );
        assert_eq!(refusal(ShortcutKey::Home, option), None);
    }

    #[test]
    fn command_with_an_arrow_or_delete_and_control_shift_sideways_edit_text() {
        let command = ShortcutModifiers::COMMAND;
        assert_eq!(
            refusal(ShortcutKey::UpArrow, command.with_shift()),
            Some(ShortcutRefusal::EditsText)
        );
        assert_eq!(
            refusal(ShortcutKey::Backspace, command),
            Some(ShortcutRefusal::EditsText)
        );
        assert_eq!(
            refusal(
                ShortcutKey::RightArrow,
                ShortcutModifiers::CONTROL.with_shift()
            ),
            Some(ShortcutRefusal::EditsText)
        );
        assert_eq!(refusal(ShortcutKey::UpArrow, command.with_option()), None);
    }

    #[test]
    fn a_reserved_or_program_key_is_refused_with_what_holds_it() {
        assert_eq!(
            refusal(ShortcutKey::Character('q'), ShortcutModifiers::COMMAND),
            Some(ShortcutRefusal::Reserved(ReservedShortcut::Quit))
        );
        let interrupt =
            KeyCombination::new(ShortcutKey::Character('c'), ShortcutModifiers::CONTROL);
        assert_eq!(
            interrupt.refusal(),
            Some(ShortcutRefusal::ProgramKey(interrupt))
        );
        let control_return =
            KeyCombination::new(ShortcutKey::Return, ShortcutModifiers::CONTROL.with_shift());
        assert_eq!(
            control_return.refusal(),
            Some(ShortcutRefusal::ProgramKey(control_return))
        );
        assert_eq!(
            refusal(
                ShortcutKey::Character('c'),
                ShortcutModifiers::CONTROL.with_option()
            ),
            None
        );
    }
}
