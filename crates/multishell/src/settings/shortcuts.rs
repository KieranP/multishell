//! Commands' and actions' keys recorded, set and worded, for the pages that
//! record them; docs/design/shortcuts.md has the rules.

use gpui::{App, Keystroke};
use multishell_core::model::settings::{
    KeyCombination, ReservedShortcut, ShortcutCommand, ShortcutKey, ShortcutModifiers,
    ShortcutOverride, ShortcutOverrides, ShortcutPlatform, ShortcutRefusal, UnavailableKeys,
};

use super::location::SettingsSection;
use crate::menus::{ShortcutMenu, combination_of, command_title, shortcuts_in_force};
use crate::words::t;
use crate::workspace_state::change;

/// What a recording row shows: the modifiers held so far, else its prompt.
pub(super) fn recorder_text(held: ShortcutModifiers, platform: ShortcutPlatform) -> String {
    match held == ShortcutModifiers::NONE {
        true => t!("shortcuts-type"),
        false => held.label(platform),
    }
}

/// What a key typed on a recording Shortcuts or Actions row asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RecorderInput {
    Cancel,
    /// Delete with no modifier: no keys.
    Clear,
    Keys(KeyCombination),
}

/// `None` for a key no shortcut can be, which the row ignores.
pub(super) fn recorder_input(keystroke: &Keystroke) -> Option<RecorderInput> {
    let is_bare = !keystroke.modifiers.modified();
    match keystroke.key.as_str() {
        "escape" => Some(RecorderInput::Cancel),
        "backspace" if is_bare => Some(RecorderInput::Clear),
        _ => combination_of(keystroke).map(RecorderInput::Keys),
    }
}

/// The cards of a Shortcuts part, top to bottom as its menu lists them.
pub(super) fn groups_of(section: SettingsSection) -> &'static [&'static [ShortcutCommand]] {
    let menu = match section {
        SettingsSection::ShortcutsFile => ShortcutMenu::File,
        SettingsSection::ShortcutsEdit => ShortcutMenu::Edit,
        SettingsSection::ShortcutsView => ShortcutMenu::View,
        SettingsSection::ShortcutsTerminal => ShortcutMenu::Terminal,
        _ => return &[],
    };
    menu.groups()
}

/// How many of a part's commands hold a change, which its sidebar row shows.
pub(super) fn changed_count(overrides: &ShortcutOverrides, section: SettingsSection) -> usize {
    groups_of(section)
        .iter()
        .flat_map(|commands| commands.iter())
        .filter(|command| overrides.get(**command).is_some())
        .count()
}

/// Why keys were refused, said in red under the recording row.
pub(super) fn refusal_text(refusal: ShortcutRefusal, platform: ShortcutPlatform) -> String {
    let is_mac = platform == ShortcutPlatform::Mac;
    match refusal {
        ShortcutRefusal::EditsText if is_mac => t!("shortcuts-refused-edits-text"),
        ShortcutRefusal::EditsText => t!("shortcuts-refused-edits-text-linux"),
        ShortcutRefusal::NeedsModifier if is_mac => t!("shortcuts-refused-needs-modifier"),
        ShortcutRefusal::NeedsModifier => t!("shortcuts-refused-needs-modifier-linux"),
        ShortcutRefusal::OptionEditsText => t!("shortcuts-refused-option-edits-text"),
        ShortcutRefusal::OptionTypesCharacter => t!("shortcuts-refused-option-character"),
        ShortcutRefusal::ProgramKey(keys) => {
            t!("shortcuts-refused-program-key", keys = keys.label(platform))
        }
        ShortcutRefusal::HeldByFixed { keys, holder } => t!(
            "shortcuts-refused-fixed",
            keys = keys.label(platform),
            command = command_title(holder)
        ),
        ShortcutRefusal::Reserved(reserved) => {
            let keys = reserved
                .combination(platform)
                .map(|it| it.label(platform))
                .unwrap_or_default();
            t!(
                "shortcuts-refused-reserved",
                keys = keys,
                purpose = reserved_use(reserved)
            )
        }
    }
}

fn reserved_use(reserved: ReservedShortcut) -> String {
    use ReservedShortcut::*;
    match reserved {
        AccessibilityShortcuts => t!("shortcuts-reserved-accessibility-shortcuts"),
        AppSwitcher => t!("shortcuts-reserved-app-switcher"),
        AppSwitcherBackwards => t!("shortcuts-reserved-app-switcher-backwards"),
        AppWindows => t!("shortcuts-reserved-app-windows"),
        Cancel => t!("shortcuts-reserved-cancel"),
        DockHiding => t!("shortcuts-reserved-dock-hiding"),
        EmojiAndSymbols => t!("shortcuts-reserved-emoji-and-symbols"),
        FinderSearch => t!("shortcuts-reserved-finder-search"),
        FullScreen => t!("shortcuts-reserved-full-screen"),
        HelpSearch => t!("shortcuts-reserved-help-search"),
        Hide => t!("shortcuts-reserved-hide"),
        HideOthers => t!("shortcuts-reserved-hide-others"),
        LockScreen => t!("shortcuts-reserved-lock-screen"),
        LogOut => t!("shortcuts-reserved-log-out"),
        LogOutNow => t!("shortcuts-reserved-log-out-now"),
        LookUp => t!("shortcuts-reserved-look-up"),
        Minimize => t!("shortcuts-reserved-minimize"),
        MinimizeAll => t!("shortcuts-reserved-minimize-all"),
        MissionControl => t!("shortcuts-reserved-mission-control"),
        NewWindow => t!("shortcuts-reserved-new-window"),
        NextInputSource => t!("shortcuts-reserved-next-input-source"),
        PreviousInputSource => t!("shortcuts-reserved-previous-input-source"),
        Quit => t!("shortcuts-reserved-quit"),
        Screenshot => t!("shortcuts-reserved-screenshot"),
        ScreenshotOfArea => t!("shortcuts-reserved-screenshot-of-area"),
        ScreenshotOfAreaToClipboard => t!("shortcuts-reserved-screenshot-of-area-to-clipboard"),
        ScreenshotToClipboard => t!("shortcuts-reserved-screenshot-to-clipboard"),
        ScreenshotTools => t!("shortcuts-reserved-screenshot-tools"),
        Send => t!("shortcuts-reserved-send"),
        Settings => t!("shortcuts-reserved-settings"),
        ShowAllTabs => t!("shortcuts-reserved-show-all-tabs"),
        SpaceLeft => t!("shortcuts-reserved-space-left"),
        SpaceRight => t!("shortcuts-reserved-space-right"),
        Spotlight => t!("shortcuts-reserved-spotlight"),
        VoiceOver => t!("shortcuts-reserved-voice-over"),
        WindowCycling => t!("shortcuts-reserved-window-cycling"),
        WindowCyclingBackwards => t!("shortcuts-reserved-window-cycling-backwards"),
    }
}

/// What a shell's line editor does with ⌃ and a letter, in emacs mode as
/// zsh, bash and fish start.
fn shell_use(keys: KeyCombination) -> Option<String> {
    let ShortcutKey::Character(character) = keys.key else {
        return None;
    };
    if keys.modifiers != ShortcutModifiers::CONTROL {
        return None;
    }
    Some(match character {
        'b' => t!("shortcuts-shell-back-one-character"),
        'l' => t!("shortcuts-shell-clear-screen"),
        'u' => t!("shortcuts-shell-delete-line"),
        'k' => t!("shortcuts-shell-delete-to-end-of-line"),
        'w' => t!("shortcuts-shell-delete-word"),
        'e' => t!("shortcuts-shell-end-of-line"),
        'f' => t!("shortcuts-shell-forward-one-character"),
        'r' => t!("shortcuts-shell-history-search"),
        'n' => t!("shortcuts-shell-next-command"),
        'y' => t!("shortcuts-shell-paste-deleted"),
        'p' => t!("shortcuts-shell-previous-command"),
        'a' => t!("shortcuts-shell-start-of-line"),
        't' => t!("shortcuts-shell-swap-characters"),
        _ => return None,
    })
}

/// What a pane gives up to the keys, said while a change holds them.
pub(super) fn warning_text(keys: KeyCombination, platform: ShortcutPlatform) -> Option<String> {
    if !keys.is_taken_from_panes(platform) {
        return None;
    }
    Some(match shell_use(keys) {
        Some(shell_use) => t!(
            "shortcuts-warning-shell",
            keys = keys.label(platform),
            purpose = shell_use
        ),
        None => t!("shortcuts-warning", keys = keys.label(platform)),
    })
}

pub(super) fn save(overrides: ShortcutOverrides, cx: &mut App) {
    change(cx, |store| store.set_shortcut_overrides(overrides));
}

/// Set where allowed; otherwise what the row says next.
pub(crate) fn take_keys(
    command: ShortcutCommand,
    keys: KeyCombination,
    cx: &mut App,
) -> Option<UnavailableKeys> {
    match shortcuts_in_force(cx).with_keys(keys, command) {
        Ok(changed) => {
            save(changed, cx);
            None
        }
        Err(unavailable) => Some(unavailable),
    }
}

pub(super) fn replace_keys(command: ShortcutCommand, keys: KeyCombination, cx: &mut App) {
    let changed = shortcuts_in_force(cx).with_keys_taken(keys, command);
    save(changed, cx);
}

/// Delete while recording: no keys, the menu item staying.
pub(crate) fn remove_keys(command: ShortcutCommand, cx: &mut App) {
    let mut changed = shortcuts_in_force(cx);
    changed.set(Some(ShortcutOverride::NoKeys), command);
    save(changed, cx);
}

/// Back on the default, or on no keys where another command took it.
pub(crate) fn follow_default(command: ShortcutCommand, cx: &mut App) {
    let mut changed = shortcuts_in_force(cx);
    changed.set(None, command);
    save(changed, cx);
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::settings) fn command_keys(character: char) -> KeyCombination {
        KeyCombination::new(
            ShortcutKey::Character(character),
            ShortcutModifiers::COMMAND,
        )
    }

    #[test]
    fn every_command_sits_in_exactly_one_card() {
        let listed: Vec<ShortcutCommand> = [
            SettingsSection::ShortcutsFile,
            SettingsSection::ShortcutsEdit,
            SettingsSection::ShortcutsView,
            SettingsSection::ShortcutsTerminal,
        ]
        .iter()
        .flat_map(|section| groups_of(*section).iter().flat_map(|it| it.iter().copied()))
        .collect();
        assert_eq!(listed.len(), ShortcutCommand::ALL.len());
        for &command in ShortcutCommand::ALL {
            assert!(listed.contains(&command), "{command:?}");
        }
    }

    #[test]
    fn a_parts_changed_count_counts_only_the_changes_among_its_own_commands() {
        let mut overrides = ShortcutOverrides::on(ShortcutPlatform::Mac);
        overrides.set(
            Some(ShortcutOverride::Keys(command_keys('k'))),
            ShortcutCommand::SplitRight,
        );
        overrides.set(Some(ShortcutOverride::NoKeys), ShortcutCommand::SplitDown);
        overrides.set(Some(ShortcutOverride::NoKeys), ShortcutCommand::NewTab);
        assert_eq!(
            changed_count(&overrides, SettingsSection::ShortcutsTerminal),
            2
        );
        assert_eq!(changed_count(&overrides, SettingsSection::ShortcutsFile), 1);
        assert_eq!(changed_count(&overrides, SettingsSection::ShortcutsView), 0);
        assert_eq!(changed_count(&overrides, SettingsSection::General), 0);
    }

    #[test]
    fn escape_cancels_whatever_is_held_and_only_a_bare_delete_clears() {
        let input = |typed: &'static str| {
            Keystroke::parse(typed)
                .ok()
                .as_ref()
                .and_then(recorder_input)
        };
        for escape in ["escape", "shift-escape", "cmd-alt-escape"] {
            assert_eq!(input(escape), Some(RecorderInput::Cancel), "{escape}");
        }
        assert_eq!(input("backspace"), Some(RecorderInput::Clear));
        assert_eq!(
            input("cmd-backspace"),
            Some(RecorderInput::Keys(KeyCombination::new(
                ShortcutKey::Backspace,
                ShortcutModifiers::COMMAND
            )))
        );
        assert_eq!(input("shift"), None);
    }

    #[test]
    fn a_control_letter_the_shell_binds_is_named_in_the_warning() {
        let control_r =
            KeyCombination::new(ShortcutKey::Character('r'), ShortcutModifiers::CONTROL);
        assert!(
            warning_text(control_r, ShortcutPlatform::Mac)
                .is_some_and(|it| it.contains(&t!("shortcuts-shell-history-search")))
        );
        assert_eq!(warning_text(command_keys('k'), ShortcutPlatform::Mac), None);
    }

    #[test]
    fn on_linux_the_page_says_its_keys_and_refusals_in_linuxs_words() {
        let overrides = ShortcutOverrides::on(ShortcutPlatform::Linux);
        let said = |spelling: &str| {
            let keys = KeyCombination::from_spelling(spelling).unwrap();
            match overrides.judge(keys, ShortcutCommand::SplitRight) {
                Err(UnavailableKeys::Refused(refusal)) => {
                    refusal_text(refusal, ShortcutPlatform::Linux)
                }
                judged => panic!("{spelling} was not refused: {judged:?}"),
            }
        };
        assert_eq!(
            said("ctrl+shift+c"),
            "Ctrl+Shift+C is Copy, which cannot change."
        );
        assert_eq!(
            said("ctrl+shift+q"),
            "Ctrl+Shift+Q is Quit Multishell, so it cannot be used here."
        );
        assert_eq!(
            said("k"),
            "A shortcut needs Ctrl, Alt or Super, unless it is an F-key."
        );
        let new_tabs = KeyCombination::from_spelling("ctrl+shift+t").unwrap();
        assert_eq!(
            overrides.judge(new_tabs, ShortcutCommand::SplitRight),
            Err(UnavailableKeys::HeldBy {
                keys: new_tabs,
                holder: ShortcutCommand::NewTab
            })
        );
    }
}
