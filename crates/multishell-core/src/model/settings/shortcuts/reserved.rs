use super::key_combination::{KeyCombination, ShortcutKey, ShortcutModifiers};
use super::platform::ShortcutPlatform;

/// A combination the system or the app keeps over its windows, which no
/// command may take and a pane gives up; Docs/design/shortcuts.md.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReservedShortcut {
    AccessibilityShortcuts,
    AppSwitcher,
    AppSwitcherBackwards,
    AppWindows,
    /// AppKit's Cancel, which closes a sheet or an alert and stops a field's edit.
    Cancel,
    /// The WindowServer takes it before a menu bar sees it.
    DockHiding,
    /// Edit > Emoji & Symbols, which AppKit adds.
    EmojiAndSymbols,
    FinderSearch,
    FullScreen,
    /// The Help menu's search field, which AppKit adds.
    HelpSearch,
    Hide,
    HideOthers,
    LockScreen,
    LogOut,
    LogOutNow,
    LookUp,
    Minimize,
    /// Window > Minimize All, the alternate AppKit shows with ⌥.
    MinimizeAll,
    MissionControl,
    /// On the system-owned list since the first build, for a reason not recorded.
    NewWindow,
    NextInputSource,
    PreviousInputSource,
    Quit,
    Screenshot,
    ScreenshotOfArea,
    ScreenshotOfAreaToClipboard,
    ScreenshotToClipboard,
    ScreenshotTools,
    /// Sends a review comment from its composer.
    Send,
    Settings,
    /// View > Show All Tabs, which AppKit adds for window tabbing.
    ShowAllTabs,
    SpaceLeft,
    SpaceRight,
    Spotlight,
    VoiceOver,
    WindowCycling,
    WindowCyclingBackwards,
}

const NONE: ShortcutModifiers = ShortcutModifiers::NONE;
const COMMAND: ShortcutModifiers = ShortcutModifiers::COMMAND;
const CONTROL: ShortcutModifiers = ShortcutModifiers::CONTROL;

const MAC_RESERVED: [(ReservedShortcut, KeyCombination); 37] = {
    use KeyCombination as K;
    use ReservedShortcut::*;
    use ShortcutKey::*;
    [
        (Quit, K::command('q', NONE)),
        (Hide, K::command('h', NONE)),
        (HideOthers, K::command('h', NONE.with_option())),
        (Minimize, K::command('m', NONE)),
        (MinimizeAll, K::command('m', NONE.with_option())),
        (VoiceOver, K::with(Function(5), COMMAND)),
        (
            AccessibilityShortcuts,
            K::with(Function(5), COMMAND.with_option()),
        ),
        (LookUp, K::command('d', CONTROL)),
        (Settings, K::command(',', NONE)),
        (DockHiding, K::command('d', NONE.with_option())),
        (FullScreen, K::command('f', CONTROL)),
        (AppSwitcher, K::with(Tab, COMMAND)),
        (Cancel, K::command('.', NONE)),
        (AppSwitcherBackwards, K::with(Tab, COMMAND.with_shift())),
        (Spotlight, K::with(Space, COMMAND)),
        (WindowCycling, K::command('`', NONE)),
        (WindowCyclingBackwards, K::command('`', NONE.with_shift())),
        (NewWindow, K::command('n', NONE.with_shift())),
        (Send, K::with(Return, COMMAND)),
        (LockScreen, K::command('q', CONTROL)),
        (LogOut, K::command('q', NONE.with_shift())),
        (LogOutNow, K::command('q', NONE.with_option().with_shift())),
        (Screenshot, K::command('3', NONE.with_shift())),
        (ScreenshotOfArea, K::command('4', NONE.with_shift())),
        (ScreenshotTools, K::command('5', NONE.with_shift())),
        (ScreenshotToClipboard, K::command('3', CONTROL.with_shift())),
        (
            ScreenshotOfAreaToClipboard,
            K::command('4', CONTROL.with_shift()),
        ),
        (SpaceLeft, K::with(LeftArrow, CONTROL)),
        (SpaceRight, K::with(RightArrow, CONTROL)),
        (MissionControl, K::with(UpArrow, CONTROL)),
        (AppWindows, K::with(DownArrow, CONTROL)),
        (FinderSearch, K::with(Space, COMMAND.with_option())),
        (PreviousInputSource, K::with(Space, CONTROL)),
        (NextInputSource, K::with(Space, CONTROL.with_option())),
        (EmojiAndSymbols, K::with(Space, CONTROL.with_command())),
        (HelpSearch, K::command('/', NONE.with_shift())),
        (ShowAllTabs, K::command('\\', NONE.with_shift())),
    ]
};

/// The app's own alone: a desktop's are its user's to set, and differ.
const LINUX_RESERVED: [(ReservedShortcut, KeyCombination); 4] = {
    use KeyCombination as K;
    use ReservedShortcut::*;
    use ShortcutKey::*;
    [
        (FullScreen, K::with(Function(11), NONE)),
        (Quit, K::with(Character('q'), CONTROL.with_shift())),
        (Send, K::with(Return, CONTROL)),
        (Settings, K::with(Character(','), CONTROL)),
    ]
};

fn reserved_on(platform: ShortcutPlatform) -> &'static [(ReservedShortcut, KeyCombination)] {
    match platform {
        ShortcutPlatform::Linux => &LINUX_RESERVED,
        ShortcutPlatform::Mac => &MAC_RESERVED,
    }
}

impl ReservedShortcut {
    pub fn holding(
        combination: KeyCombination,
        platform: ShortcutPlatform,
    ) -> Option<ReservedShortcut> {
        reserved_on(platform)
            .iter()
            .find(|(_, it)| *it == combination)
            .map(|(reserved, _)| *reserved)
    }

    /// The keys it keeps, which a refusal names.
    pub fn combination(self, platform: ShortcutPlatform) -> Option<KeyCombination> {
        reserved_on(platform)
            .iter()
            .find(|(it, _)| *it == self)
            .map(|(_, combination)| *combination)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn the_docks_hiding_keys_are_reserved_so_no_command_sits_on_them() {
        let keys = KeyCombination::new(ShortcutKey::Character('d'), COMMAND.with_option());
        assert_eq!(
            ReservedShortcut::holding(keys, ShortcutPlatform::Mac),
            Some(ReservedShortcut::DockHiding)
        );
    }

    #[test]
    fn no_two_reserved_entries_name_the_same_keys_or_the_same_shortcut() {
        for platform in [ShortcutPlatform::Mac, ShortcutPlatform::Linux] {
            let reserved = reserved_on(platform);
            let combinations: HashSet<_> = reserved.iter().map(|(_, it)| *it).collect();
            let shortcuts: HashSet<_> = reserved.iter().map(|(it, _)| *it).collect();
            assert_eq!(combinations.len(), reserved.len());
            assert_eq!(shortcuts.len(), reserved.len());
        }
    }
}
