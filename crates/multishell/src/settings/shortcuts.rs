//! Settings > Shortcuts: each menu's commands beside their default keys and
//! the user's, recorded in place; Docs/design/shortcuts.md has the rules.

use gpui::{
    AnyElement, App, Context, Keystroke, Modifiers, SharedString, div, prelude::*, px, svg,
};
use multishell_core::model::settings::{
    KeyCombination, ReservedShortcut, ShortcutCommand, ShortcutKey, ShortcutModifiers,
    ShortcutOverride, ShortcutOverrides, ShortcutPlatform, ShortcutRefusal,
};

use super::colors::SettingsColors;
use super::controls::{
    keys_button, keys_face, override_start_button, prominent_button, symbol_button, text_button,
};
use super::form::{
    FormRow, SMALL_LINE_HEIGHT, SMALL_TEXT_SIZE, column_headings, global_value, group,
    override_columns, setting_name,
};
use super::location::SettingsSection;
use super::window::SettingsView;
use crate::components::screen_reader::{ScreenReaderText, read_text};
use crate::icons::Icon;
use crate::menus::shortcuts_in_force;
use crate::words::t;
use crate::workspace_state::change;

/// What the last keys typed on a recording row met, short of being set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RecordedKeys {
    Refused(ShortcutRefusal),
    /// Another command holds them; Replace leaves it none.
    Taken {
        keys: KeyCombination,
        holder: ShortcutCommand,
    },
}

/// What giving `keys` to `command` would do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShortcutJudgement {
    Allowed,
    Refused(ShortcutRefusal),
    Taken(ShortcutCommand),
}

pub(crate) fn judge(
    overrides: &ShortcutOverrides,
    keys: KeyCombination,
    command: ShortcutCommand,
) -> ShortcutJudgement {
    if command.is_fixed() {
        return ShortcutJudgement::Refused(ShortcutRefusal::HeldByFixed {
            keys: overrides.keys(command).unwrap_or(keys),
            holder: command,
        });
    }
    if let Some(refusal) = keys.refusal(overrides.platform()) {
        return ShortcutJudgement::Refused(refusal);
    }
    match overrides.command_holding(keys) {
        Some(holder) if holder != command && holder.is_fixed() => {
            ShortcutJudgement::Refused(ShortcutRefusal::HeldByFixed { keys, holder })
        }
        Some(holder) if holder != command => ShortcutJudgement::Taken(holder),
        _ => ShortcutJudgement::Allowed,
    }
}

/// The overrides with `keys` set where allowed, and what stopped them otherwise.
pub(crate) fn with_keys(
    overrides: &ShortcutOverrides,
    keys: KeyCombination,
    command: ShortcutCommand,
) -> Result<ShortcutOverrides, RecordedKeys> {
    match judge(overrides, keys, command) {
        ShortcutJudgement::Allowed => {
            let mut changed = overrides.clone();
            changed.set(Some(ShortcutOverride::Keys(keys)), command);
            Ok(changed)
        }
        ShortcutJudgement::Refused(refusal) => Err(RecordedKeys::Refused(refusal)),
        ShortcutJudgement::Taken(holder) => Err(RecordedKeys::Taken { keys, holder }),
    }
}

/// Replace's answer: the keys set, the command that held them left none.
pub(crate) fn replaced(
    overrides: &ShortcutOverrides,
    keys: KeyCombination,
    command: ShortcutCommand,
) -> ShortcutOverrides {
    let mut changed = overrides.clone();
    match judge(overrides, keys, command) {
        ShortcutJudgement::Refused(_) => {}
        ShortcutJudgement::Allowed => changed.set(Some(ShortcutOverride::Keys(keys)), command),
        ShortcutJudgement::Taken(holder) => {
            changed.set(Some(ShortcutOverride::NoKeys), holder);
            changed.set(Some(ShortcutOverride::Keys(keys)), command);
        }
    }
    changed
}

/// The command whose change took this one's default, which leaves it none;
/// `None` where it has its keys or a change of its own.
pub(crate) fn holder_of_default(
    overrides: &ShortcutOverrides,
    command: ShortcutCommand,
) -> Option<ShortcutCommand> {
    if overrides.get(command).is_some() {
        return None;
    }
    overrides
        .command_holding(overrides.default_keys(command)?)
        .filter(|holder| *holder != command)
}

pub(super) fn held_modifiers(held: Modifiers) -> ShortcutModifiers {
    ShortcutModifiers {
        control: held.control,
        option: held.alt,
        shift: held.shift,
        command: held.platform,
    }
}

/// What a recording row shows: the modifiers held so far, else its prompt.
pub(super) fn recorder_text(held: ShortcutModifiers, platform: ShortcutPlatform) -> String {
    match held == ShortcutModifiers::NONE {
        true => t!("shortcuts-type"),
        false => held.label(platform),
    }
}

/// GPUI's names for the keys without a character.
const NAMED_KEYS: [(ShortcutKey, &str); 13] = [
    (ShortcutKey::Tab, "tab"),
    (ShortcutKey::Return, "enter"),
    (ShortcutKey::Space, "space"),
    (ShortcutKey::Backspace, "backspace"),
    (ShortcutKey::ForwardDelete, "delete"),
    (ShortcutKey::Home, "home"),
    (ShortcutKey::End, "end"),
    (ShortcutKey::PageUp, "pageup"),
    (ShortcutKey::PageDown, "pagedown"),
    (ShortcutKey::LeftArrow, "left"),
    (ShortcutKey::RightArrow, "right"),
    (ShortcutKey::UpArrow, "up"),
    (ShortcutKey::DownArrow, "down"),
];

/// Keys as GPUI spells them to bind, `alt-cmd-left`.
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
        key => text.extend(
            NAMED_KEYS
                .iter()
                .filter(|(named, _)| *named == key)
                .map(|(_, name)| *name),
        ),
    }
    text
}

/// A typed key as the state file keeps it; `None` for a modifier alone or a
/// key no command may name.
pub(crate) fn combination_of(keystroke: &Keystroke) -> Option<KeyCombination> {
    let modifiers = held_modifiers(keystroke.modifiers);
    let word = keystroke.key.as_str();
    let key = match NAMED_KEYS.iter().find(|(_, name)| *name == word) {
        Some((key, _)) => *key,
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

/// What a key typed on a recording Shortcuts or Actions row asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RecorderInput {
    Cancel,
    /// Delete with no modifier: no keys.
    Clear,
    Keys(KeyCombination),
}

/// `None` for a key no shortcut can be, which the row ignores.
pub(crate) fn recorder_input(keystroke: &Keystroke) -> Option<RecorderInput> {
    let is_bare = !keystroke.modifiers.modified();
    match keystroke.key.as_str() {
        "escape" => Some(RecorderInput::Cancel),
        "backspace" if is_bare => Some(RecorderInput::Clear),
        _ => combination_of(keystroke).map(RecorderInput::Keys),
    }
}

/// The cards of a Shortcuts part, top to bottom as its menu lists them.
pub(crate) fn groups_of(section: SettingsSection) -> &'static [&'static [ShortcutCommand]] {
    use ShortcutCommand::*;
    match section {
        SettingsSection::ShortcutsFile => &[
            &[NewProject, NewWorktree],
            &[NewTab, NewShellTab, NewAgentTab],
            &[OpenInEditor],
            &[ClosePane, CloseTab],
        ],
        SettingsSection::ShortcutsEdit => &[
            &[Undo, Redo],
            &[Cut, Copy, Paste, SelectAll],
            &[Find, FindNext, FindPrevious, CloseFind],
        ],
        SettingsSection::ShortcutsView => &[
            &[ToggleAgentBoard],
            &[FilesPane, SearchPane, ChangesPane, ReviewPane],
            &[QuickSwitcher, QuickSwitcherCommands, FilterProjects],
        ],
        SettingsSection::ShortcutsTerminal => &[
            &[SplitRight, SplitDown],
            &[FocusNextPane, FocusPreviousPane],
            &[NextTab, PreviousTab],
            &[MoveTabToNewGroup, FocusNextGroup, FocusPreviousGroup],
        ],
        _ => &[],
    }
}

/// How many of a part's commands hold a change, which its sidebar row shows.
pub(crate) fn changed_count(overrides: &ShortcutOverrides, section: SettingsSection) -> usize {
    groups_of(section)
        .iter()
        .flat_map(|commands| commands.iter())
        .filter(|command| overrides.get(**command).is_some())
        .count()
}

/// The menu item's title, which the page lists the command by.
pub(crate) fn command_title(command: ShortcutCommand) -> String {
    use ShortcutCommand::*;
    match command {
        NewTab => t!("menu-new-tab"),
        NewShellTab => t!("menu-new-shell-tab"),
        NewAgentTab => t!("menu-new-agent-tab"),
        NewWorktree => t!("menu-new-worktree"),
        NewProject => t!("menu-new-project"),
        OpenInEditor => t!("action-open-in-editor"),
        ClosePane => t!("menu-close-pane"),
        CloseTab => t!("menu-close-tab"),
        Undo => t!("menu-undo"),
        Redo => t!("menu-redo"),
        Cut => t!("menu-cut"),
        Copy => t!("action-copy"),
        Paste => t!("menu-paste"),
        SelectAll => t!("menu-select-all"),
        Find => t!("menu-find-item"),
        FindNext => t!("menu-find-next"),
        FindPrevious => t!("menu-find-previous"),
        CloseFind => t!("menu-close-find"),
        ToggleAgentBoard => t!("label-agents-dashboard"),
        QuickSwitcher => t!("menu-quick-switcher"),
        QuickSwitcherCommands => t!("menu-quick-switcher-commands"),
        FilesPane => t!("menu-files-pane"),
        FilterProjects => t!("menu-filter-projects"),
        ChangesPane => t!("menu-changes-pane"),
        ReviewPane => t!("menu-review-pane"),
        SearchPane => t!("menu-search-pane"),
        SplitRight => t!("menu-split-right"),
        SplitDown => t!("menu-split-down"),
        FocusNextPane => t!("menu-focus-next-pane"),
        FocusPreviousPane => t!("menu-focus-previous-pane"),
        MoveTabToNewGroup => t!("menu-move-tab-to-new-group"),
        FocusNextGroup => t!("menu-focus-next-group"),
        FocusPreviousGroup => t!("menu-focus-previous-group"),
        NextTab => t!("menu-next-tab"),
        PreviousTab => t!("menu-previous-tab"),
    }
}

/// Why keys were refused, said in red under the recording row.
pub(crate) fn refusal_text(refusal: ShortcutRefusal, platform: ShortcutPlatform) -> String {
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
pub(crate) fn warning_text(keys: KeyCombination, platform: ShortcutPlatform) -> Option<String> {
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

fn save(overrides: ShortcutOverrides, cx: &mut App) {
    change(cx, |store| store.set_shortcut_overrides(overrides));
}

/// Set where allowed; otherwise what the row says next.
pub(super) fn take_keys(
    command: ShortcutCommand,
    keys: KeyCombination,
    cx: &mut App,
) -> Option<RecordedKeys> {
    match with_keys(&shortcuts_in_force(cx), keys, command) {
        Ok(changed) => {
            save(changed, cx);
            None
        }
        Err(recorded) => Some(recorded),
    }
}

pub(super) fn replace_keys(command: ShortcutCommand, keys: KeyCombination, cx: &mut App) {
    let changed = replaced(&shortcuts_in_force(cx), keys, command);
    save(changed, cx);
}

/// Delete while recording: no keys, the menu item staying.
pub(super) fn remove_keys(command: ShortcutCommand, cx: &mut App) {
    let mut changed = shortcuts_in_force(cx);
    changed.set(Some(ShortcutOverride::NoKeys), command);
    save(changed, cx);
}

/// Back on the default, or on no keys where another command took it.
pub(super) fn follow_default(command: ShortcutCommand, cx: &mut App) {
    let mut changed = shortcuts_in_force(cx);
    changed.set(None, command);
    save(changed, cx);
}

/// The reset arrow: done, or a question where another command holds the default.
fn reset_keys(command: ShortcutCommand, cx: &mut App) -> Option<RecordedKeys> {
    let Some(default) = shortcuts_in_force(cx).default_keys(command) else {
        follow_default(command, cx);
        return None;
    };
    take_keys(command, default, cx).filter(|it| matches!(it, RecordedKeys::Taken { .. }))
}

/// Restore Defaults in the header, asking once in place before it clears every change.
pub(super) fn restore_button(
    is_asking: bool,
    colors: SettingsColors,
    cx: &Context<SettingsView>,
) -> AnyElement {
    let is_changed = !shortcuts_in_force(cx).is_empty();
    if is_asking {
        return div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(
                read_text("restore-question", t!("shortcuts-restore-question"))
                    .text_size(px(SMALL_TEXT_SIZE))
                    .text_color(colors.secondary_text)
                    .whitespace_nowrap(),
            )
            .child(
                text_button(
                    "shortcuts-restore-cancel",
                    t!("action-cancel"),
                    false,
                    true,
                    colors,
                )
                .on_click(cx.listener(|view, _, _, cx| {
                    view.end_shortcuts_edit();
                    cx.notify();
                })),
            )
            .child(
                text_button(
                    "shortcuts-restore",
                    t!("shortcuts-restore"),
                    true,
                    true,
                    colors,
                )
                .on_click(cx.listener(|view, _, _, cx| {
                    view.end_shortcuts_edit();
                    save(ShortcutOverrides::on(shortcuts_in_force(cx).platform()), cx);
                    cx.notify();
                })),
            )
            .into_any_element();
    }
    text_button(
        "shortcuts-restore-defaults",
        t!("shortcuts-restore-defaults"),
        false,
        is_changed,
        colors,
    )
    .debug_selector(|| "shortcuts-restore-defaults".to_owned())
    .when(is_changed, |button| {
        button.on_click(cx.listener(|view, _, _, cx| {
            view.end_shortcuts_edit();
            view.is_asking_to_restore = true;
            cx.notify();
        }))
    })
    .into_any_element()
}

/// The part's cards, the first heading the columns the rest share.
pub(super) fn groups(
    view: &SettingsView,
    section: SettingsSection,
    colors: SettingsColors,
    cx: &Context<SettingsView>,
) -> Vec<AnyElement> {
    let overrides = shortcuts_in_force(cx);
    groups_of(section)
        .iter()
        .enumerate()
        .map(|(index, commands)| {
            let headings = (index == 0).then(|| {
                column_headings(
                    SharedString::default(),
                    t!("shortcuts-column-default").into(),
                    t!("shortcuts-column-yours").into(),
                    colors,
                )
            });
            let rows = commands
                .iter()
                .map(|command| FormRow::Row(row(view, *command, &overrides, colors, cx)));
            group(None, headings.into_iter().chain(rows).collect(), colors)
        })
        .collect()
}

fn recording_hint(platform: ShortcutPlatform) -> String {
    match platform {
        ShortcutPlatform::Linux => t!("shortcuts-recording-hint-linux"),
        ShortcutPlatform::Mac => t!("shortcuts-recording-hint"),
    }
}

pub(super) fn keys_note(id: &'static str, text: String, color: gpui::Hsla) -> AnyElement {
    read_text(id, text)
        .text_size(px(SMALL_TEXT_SIZE))
        .line_height(px(SMALL_LINE_HEIGHT))
        .text_color(color)
        .into_any_element()
}

/// A command's title, its default keys, and the user's, recorded in place.
fn row(
    view: &SettingsView,
    command: ShortcutCommand,
    overrides: &ShortcutOverrides,
    colors: SettingsColors,
    cx: &Context<SettingsView>,
) -> AnyElement {
    let is_changed = overrides.get(command).is_some();
    let is_recording = view.recording == Some(command);
    let recorded = view.recorded.filter(|_| is_recording);
    let platform = overrides.platform();
    let label = |keys: Option<KeyCombination>| {
        keys.map_or_else(|| t!("shortcuts-none"), |it| it.label(platform))
    };
    let default_label = label(overrides.default_keys(command));
    let title = command_title(command);
    let id = command.word();
    let change_help = t!("shortcuts-change-help", command = title.clone());
    let own: Vec<AnyElement> = if command.is_fixed() {
        vec![
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(7.5))
                .text_size(px(super::form::CONTROL_TEXT_SIZE))
                .text_color(colors.secondary_text)
                .child(
                    svg()
                        .path(Icon::LockOutline.path())
                        .size(px(11.5))
                        .text_color(colors.secondary_text),
                )
                .child(read_text("fixed", t!("shortcuts-fixed")))
                .into_any_element(),
        ]
    } else if let Some(RecordedKeys::Taken { keys, .. }) = recorded {
        let keys = keys.label(platform);
        vec![
            keys_face(id, keys.clone(), false, colors)
                .bg(gpui::transparent_black())
                .border_color(gpui::transparent_black())
                .shadow_none()
                .text_color(colors.secondary_text)
                .reads_as(keys)
                .into_any_element(),
        ]
    } else if is_recording {
        let held = recorder_text(view.held_modifiers, platform);
        vec![
            keys_face(id, held, true, colors)
                .reads_as(t!("shortcuts-type"))
                .into_any_element(),
        ]
    } else if is_changed {
        vec![
            keys_button(id, label(overrides.keys(command)), change_help, colors)
                .on_click(cx.listener(move |view, _, _, cx| view.start_recording(command, cx)))
                .into_any_element(),
            symbol_button(
                SharedString::from(format!("{id}-reset")),
                Icon::UseGlobal,
                t!("shortcuts-reset-help", keys = default_label.clone()),
                colors,
            )
            .debug_selector(move || format!("{id}-reset"))
            .on_click(cx.listener(move |view, _, _, cx| {
                view.end_shortcuts_edit();
                view.recorded = reset_keys(command, cx);
                view.recording = view.recorded.map(|_| command);
                cx.notify();
            }))
            .into_any_element(),
        ]
    } else {
        vec![
            override_start_button(id, change_help, colors)
                .on_click(cx.listener(move |view, _, _, cx| view.start_recording(command, cx)))
                .into_any_element(),
        ]
    };
    let mut notes: Vec<AnyElement> = Vec::new();
    match recorded {
        Some(RecordedKeys::Taken { keys, holder }) => notes.push(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().child(keys_note(
                    "taken",
                    t!(
                        "shortcuts-taken",
                        keys = keys.label(platform),
                        command = command_title(holder)
                    ),
                    colors.warning,
                )))
                .child(
                    text_button(
                        SharedString::from(format!("{id}-cancel")),
                        t!("action-cancel"),
                        false,
                        true,
                        colors,
                    )
                    .on_click(cx.listener(|view, _, _, cx| view.end_recording(cx))),
                )
                .child(
                    prominent_button(
                        SharedString::from(format!("{id}-replace")),
                        t!("shortcuts-replace"),
                        colors,
                    )
                    .debug_selector(move || format!("{id}-replace"))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.replace_keys(command, keys, cx);
                    })),
                )
                .into_any_element(),
        ),
        Some(RecordedKeys::Refused(refusal)) => {
            notes.push(keys_note(
                "refusal",
                refusal_text(refusal, platform),
                colors.destructive,
            ));
            notes.push(keys_note(
                "hint",
                recording_hint(platform),
                colors.secondary_text,
            ));
        }
        None if is_recording => {
            notes.push(keys_note(
                "hint",
                recording_hint(platform),
                colors.secondary_text,
            ));
        }
        None => {
            if let Some(ShortcutOverride::Keys(keys)) = overrides.get(command)
                && let Some(warning) = warning_text(keys, platform)
            {
                notes.push(keys_note("warning", warning, colors.warning));
            }
            if let Some(holder) = holder_of_default(overrides, command) {
                notes.push(keys_note(
                    "default-taken",
                    t!(
                        "shortcuts-default-taken",
                        keys = default_label.clone(),
                        command = command_title(holder)
                    ),
                    colors.warning,
                ));
            }
        }
    }
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(override_columns(
            setting_name(title, is_changed, colors),
            global_value(default_label, colors),
            own,
        ))
        .children(notes)
        .into_any_element()
}

/// Records keys on the row in place of the window's own bindings, the menus
/// included, while a row records.
pub(super) fn intercept(
    view: &mut SettingsView,
    keystroke: &Keystroke,
    cx: &mut Context<SettingsView>,
) -> bool {
    let Some(command) = view.recording else {
        return false;
    };
    if matches!(view.recorded, Some(RecordedKeys::Taken { .. })) {
        return false;
    }
    let Some(input) = recorder_input(keystroke) else {
        return true;
    };
    match input {
        RecorderInput::Cancel => view.end_recording(cx),
        RecorderInput::Clear => {
            remove_keys(command, cx);
            view.end_recording(cx);
        }
        RecorderInput::Keys(keys) => {
            view.recorded = take_keys(command, keys, cx);
            if view.recorded.is_none() {
                view.recording = None;
            }
            cx.notify();
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command_keys(character: char) -> KeyCombination {
        KeyCombination::new(
            ShortcutKey::Character(character),
            ShortcutModifiers::COMMAND,
        )
    }

    #[test]
    fn keys_free_of_every_rule_are_set_on_the_command() {
        let changed = with_keys(
            &ShortcutOverrides::on(ShortcutPlatform::Mac),
            command_keys('k'),
            ShortcutCommand::SplitRight,
        );
        assert_eq!(
            changed.map(|it| it.keys(ShortcutCommand::SplitRight)),
            Ok(Some(command_keys('k')))
        );
    }

    #[test]
    fn keys_another_command_holds_are_asked_about_and_replace_leaves_it_none() {
        let overrides = ShortcutOverrides::on(ShortcutPlatform::Mac);
        let taken = with_keys(&overrides, command_keys('t'), ShortcutCommand::SplitRight);
        assert_eq!(
            taken,
            Err(RecordedKeys::Taken {
                keys: command_keys('t'),
                holder: ShortcutCommand::NewTab
            })
        );
        let replaced = replaced(&overrides, command_keys('t'), ShortcutCommand::SplitRight);
        assert_eq!(
            replaced.keys(ShortcutCommand::SplitRight),
            Some(command_keys('t'))
        );
        assert_eq!(replaced.keys(ShortcutCommand::NewTab), None);
    }

    #[test]
    fn a_fixed_commands_keys_are_refused_and_never_taken() {
        let judged = judge(
            &ShortcutOverrides::on(ShortcutPlatform::Mac),
            command_keys('c'),
            ShortcutCommand::SplitRight,
        );
        assert_eq!(
            judged,
            ShortcutJudgement::Refused(ShortcutRefusal::HeldByFixed {
                keys: command_keys('c'),
                holder: ShortcutCommand::Copy
            })
        );
    }

    #[test]
    fn keys_the_core_refuses_are_refused_with_its_reason() {
        let bare = KeyCombination::new(ShortcutKey::Character('k'), ShortcutModifiers::NONE);
        assert_eq!(
            judge(
                &ShortcutOverrides::on(ShortcutPlatform::Mac),
                bare,
                ShortcutCommand::SplitRight
            ),
            ShortcutJudgement::Refused(ShortcutRefusal::NeedsModifier)
        );
    }

    #[test]
    fn a_command_whose_default_another_holds_unasked_names_that_command() {
        let mut overrides = ShortcutOverrides::on(ShortcutPlatform::Mac);
        overrides.set(
            Some(ShortcutOverride::Keys(command_keys('d'))),
            ShortcutCommand::NewTab,
        );
        assert_eq!(
            holder_of_default(&overrides, ShortcutCommand::SplitRight),
            Some(ShortcutCommand::NewTab)
        );
        assert_eq!(holder_of_default(&overrides, ShortcutCommand::NewTab), None);
    }

    #[test]
    fn every_changeable_command_sits_in_exactly_one_card() {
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
        for command in ShortcutCommand::ALL {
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
            match judge(&overrides, keys, ShortcutCommand::SplitRight) {
                ShortcutJudgement::Refused(refusal) => {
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
        assert_eq!(
            judge(
                &overrides,
                KeyCombination::from_spelling("ctrl+shift+t").unwrap(),
                ShortcutCommand::SplitRight
            ),
            ShortcutJudgement::Taken(ShortcutCommand::NewTab)
        );
    }
}
