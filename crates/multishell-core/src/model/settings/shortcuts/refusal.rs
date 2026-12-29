use super::command::ShortcutCommand;
use super::key_combination::{KeyCombination, ShortcutKey, ShortcutModifiers};
use super::platform::ShortcutPlatform;
use super::reserved::ReservedShortcut;

/// Why keys cannot be a command's, said under the row while it records.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShortcutRefusal {
    /// ⌘ with an arrow or Delete, or ⌃⇧ with a sideways arrow, moves, selects
    /// or deletes to a line's ends in every text field; Ctrl does on Linux.
    EditsText,
    /// A fixed command, Copy or Undo say, holds the keys and cannot let them go.
    HeldByFixed {
        keys: KeyCombination,
        holder: ShortcutCommand,
    },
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

/// Keys a text field or a file tab moves, selects or deletes by with Ctrl on
/// Linux, Shift also selecting.
const LINUX_EDITING_KEYS: [ShortcutKey; 6] = [
    ShortcutKey::LeftArrow,
    ShortcutKey::RightArrow,
    ShortcutKey::Home,
    ShortcutKey::End,
    ShortcutKey::Backspace,
    ShortcutKey::ForwardDelete,
];

impl KeyCombination {
    /// Why no command may have these keys, whoever holds them; `None` where
    /// one may. docs/design/shortcuts.md has the rules.
    pub(crate) fn refusal(&self, platform: ShortcutPlatform) -> Option<ShortcutRefusal> {
        match platform {
            ShortcutPlatform::Linux => self.linux_refusal(),
            ShortcutPlatform::Mac => self.mac_refusal(),
        }
    }

    /// Whether a program in a pane could have read the keys, which go to the
    /// command instead.
    pub fn is_taken_from_panes(&self, platform: ShortcutPlatform) -> bool {
        let held = self.modifiers;
        match platform {
            ShortcutPlatform::Linux => {
                !held.command && !(held.control && (held.shift || held.option))
            }
            ShortcutPlatform::Mac => !held.command,
        }
    }

    /// Alt types no character on Linux, so a character may have it.
    fn linux_refusal(&self) -> Option<ShortcutRefusal> {
        let held = self.modifiers;
        let is_function_key = matches!(self.key, ShortcutKey::Function(_));
        if !is_function_key && !held.control && !held.option && !held.command {
            return Some(ShortcutRefusal::NeedsModifier);
        }
        let control = ShortcutModifiers::CONTROL;
        let edits_text = (held == control || held == control.with_shift())
            && LINUX_EDITING_KEYS.contains(&self.key);
        let breaks_line =
            held == ShortcutModifiers::NONE.with_option() && self.key == ShortcutKey::Return;
        if edits_text || breaks_line {
            return Some(ShortcutRefusal::EditsText);
        }
        if let Some(reserved) = ReservedShortcut::holding(*self, ShortcutPlatform::Linux) {
            return Some(ShortcutRefusal::Reserved(reserved));
        }
        self.is_program_key()
            .then_some(ShortcutRefusal::ProgramKey(*self))
    }

    fn is_program_key(&self) -> bool {
        self.modifiers == ShortcutModifiers::CONTROL
            && matches!(self.key, ShortcutKey::Character(it) if PROGRAM_CHARACTERS.contains(&it))
    }

    fn mac_refusal(&self) -> Option<ShortcutRefusal> {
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
        if let Some(reserved) = ReservedShortcut::holding(*self, ShortcutPlatform::Mac) {
            return Some(ShortcutRefusal::Reserved(reserved));
        }
        // The pane types ⌃↩ with any other modifier before any menu sees it.
        let control_return = self.key == ShortcutKey::Return && modifiers.control;
        (self.is_program_key() || control_return).then_some(ShortcutRefusal::ProgramKey(*self))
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
        KeyCombination::new(key, modifiers).refusal(ShortcutPlatform::Mac)
    }

    #[test]
    fn on_linux_the_keys_fields_panes_and_the_app_need_are_refused_and_the_rest_allowed() {
        let refusal = |spelling: &str| {
            KeyCombination::from_spelling(spelling)
                .unwrap()
                .refusal(ShortcutPlatform::Linux)
        };
        for spelling in ["k", "shift+k", "home"] {
            assert_eq!(
                refusal(spelling),
                Some(ShortcutRefusal::NeedsModifier),
                "{spelling}"
            );
        }
        for spelling in [
            "ctrl+left",
            "ctrl+shift+right",
            "ctrl+backspace",
            "ctrl+shift+home",
            "alt+enter",
        ] {
            assert_eq!(
                refusal(spelling),
                Some(ShortcutRefusal::EditsText),
                "{spelling}"
            );
        }
        for (spelling, reserved) in [
            ("ctrl+shift+q", ReservedShortcut::Quit),
            ("ctrl+comma", ReservedShortcut::Settings),
            ("f11", ReservedShortcut::FullScreen),
            ("ctrl+enter", ReservedShortcut::Send),
        ] {
            assert_eq!(
                refusal(spelling),
                Some(ShortcutRefusal::Reserved(reserved)),
                "{spelling}"
            );
        }
        for spelling in ["ctrl+c", "ctrl+d", "ctrl+bracket_left"] {
            assert!(
                matches!(refusal(spelling), Some(ShortcutRefusal::ProgramKey(_))),
                "{spelling}"
            );
        }
        for spelling in ["alt+l", "ctrl+alt+d", "cmd+q", "ctrl+r", "f5"] {
            assert_eq!(refusal(spelling), None, "{spelling}");
        }
    }

    #[test]
    fn on_a_mac_the_keys_the_system_and_appkit_keep_are_refused_by_their_names() {
        use ReservedShortcut::*;
        for (keys, reserved) in [
            ("⌘.", Cancel),
            ("⇧⌘\\", ShowAllTabs),
            ("⇧⌘/", HelpSearch),
            ("⇧⌘Q", LogOut),
            ("⌥⇧⌘Q", LogOutNow),
            ("⌃⌘Q", LockScreen),
            ("⇧⌘3", Screenshot),
            ("⇧⌘4", ScreenshotOfArea),
            ("⇧⌘5", ScreenshotTools),
            ("⌃⇧⌘3", ScreenshotToClipboard),
            ("⌃⇧⌘4", ScreenshotOfAreaToClipboard),
            ("⌃←", SpaceLeft),
            ("⌃→", SpaceRight),
            ("⌃↑", MissionControl),
            ("⌃↓", AppWindows),
            ("⌃Space", PreviousInputSource),
            ("⌃⌥Space", NextInputSource),
            ("⌃⌘Space", EmojiAndSymbols),
            ("⌘Space", Spotlight),
            ("⌥⌘Space", FinderSearch),
            ("⌘⇥", AppSwitcher),
            ("⇧⌘⇥", AppSwitcherBackwards),
            ("⌘`", WindowCycling),
            ("⇧⌘`", WindowCyclingBackwards),
            ("⌘F5", VoiceOver),
            ("⌥⌘F5", AccessibilityShortcuts),
            ("⌃⌘D", LookUp),
            ("⌥⌘M", MinimizeAll),
        ] {
            let combination = KeyCombination::from_glyphs(keys).unwrap();
            assert_eq!(
                combination.refusal(ShortcutPlatform::Mac),
                Some(ShortcutRefusal::Reserved(reserved)),
                "{keys}"
            );
        }
    }

    #[test]
    fn keys_a_program_could_have_read_are_taken_from_the_panes() {
        let is_taken = |spelling: &str, platform| {
            KeyCombination::from_spelling(spelling)
                .unwrap()
                .is_taken_from_panes(platform)
        };
        for (spelling, mac, linux) in [
            ("cmd+k", false, false),
            ("ctrl+r", true, true),
            ("ctrl+shift+r", true, false),
            ("ctrl+alt+r", true, false),
            ("alt+r", true, true),
            ("f5", true, true),
        ] {
            assert_eq!(is_taken(spelling, ShortcutPlatform::Mac), mac, "{spelling}");
            assert_eq!(
                is_taken(spelling, ShortcutPlatform::Linux),
                linux,
                "{spelling}"
            );
        }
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
            interrupt.refusal(ShortcutPlatform::Mac),
            Some(ShortcutRefusal::ProgramKey(interrupt))
        );
        let control_return =
            KeyCombination::new(ShortcutKey::Return, ShortcutModifiers::CONTROL.with_shift());
        assert_eq!(
            control_return.refusal(ShortcutPlatform::Mac),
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
