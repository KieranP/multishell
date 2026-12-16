//! File tabs and the All changes tab: a worktree's files read through its
//! host's daemon, drawn with their changes. See Docs/design/files/file-tabs.md.

mod all_changes;
mod all_changes_view;
mod bar_menu;
mod change_anchor;
mod change_steps;
mod diff_rows;
mod diff_view;
mod file_changes;
mod file_tab;
mod file_tab_bar;
mod file_tab_menus;
mod file_tab_scroll;
mod file_tab_selection;
mod file_tab_view;
mod find_matches;
mod image_copies;
mod notice;
mod scroll_place;
mod side_spans;
mod text_keys;
mod text_menu;
mod text_selection;
mod word_diff;

use gpui::{App, AppContext, Context, Entity, OperatingSystem, SharedString, Window, actions};
use multishell_daemon::ChangeKind;

pub(crate) use all_changes::{AllChangesTab, LitFileMoved};
pub(crate) use change_steps::BarRefusal;
pub(crate) use file_changes::{FilesChanged, hear_files_changed};
pub(crate) use file_tab::{FileTab, GoTo};
pub(crate) use file_tab_scroll::file_tab_scrolls;
pub(crate) use file_tab_view::change_scope_segments;
pub(crate) use find_matches::FindBarReport;
pub(crate) use find_matches::LineMatch;

use crate::app::{Shortcut, window_keys};
use crate::appearance::Appearance;
use crate::components::text_field::{TextField, TextFieldColors};
use crate::terminal::MONOSPACED_FAMILY;
use crate::theme::{InterfaceColorKey, InterfaceSection};
use crate::words::t;
use crate::workspace_state::saved_workspace;

actions!(
    files,
    [
        FindInFile,
        FindNext,
        FindPrevious,
        CloseFind,
        CopySelection,
        SelectAll
    ]
);

pub(crate) const KEY_CONTEXT: &str = "FileTab";
/// The find field over a file or All changes tab.
pub(crate) const FIND_FIELD_KEY_CONTEXT: &str = "FileTab > TextField";

/// Return in the field steps on, and Shift+Return back.
pub(crate) fn find_field_shortcuts() -> Vec<Shortcut> {
    vec![("shift-enter", Box::new(FindPrevious))]
}

/// A file tab holds no shell, so Ctrl and a letter are free off macOS.
pub(crate) fn shortcuts(os: OperatingSystem) -> Vec<Shortcut> {
    let mut shortcuts: Vec<Shortcut> = vec![
        (window_keys(os, "cmd-f", "ctrl-f"), Box::new(FindInFile)),
        (window_keys(os, "cmd-g", "ctrl-g"), Box::new(FindNext)),
        (
            window_keys(os, "cmd-shift-g", "ctrl-shift-g"),
            Box::new(FindPrevious),
        ),
        (window_keys(os, "cmd-c", "ctrl-c"), Box::new(CopySelection)),
        (window_keys(os, "cmd-a", "ctrl-a"), Box::new(SelectAll)),
    ];
    // Escape in the field closes it everywhere; only macOS has a key of its own.
    if os == OperatingSystem::Mac {
        shortcuts.push(("alt-cmd-f", Box::new(CloseFind)));
    }
    shortcuts.extend(text_keys::shortcuts(os));
    shortcuts
}

/// A change's colour in the theme's Git section, as the Files panel's letters wear it.
pub(crate) fn change_color_key(change: ChangeKind) -> InterfaceColorKey {
    match change {
        ChangeKind::Added => InterfaceColorKey::Added,
        ChangeKind::Deleted => InterfaceColorKey::Removed,
        ChangeKind::Modified => InterfaceColorKey::Changed,
    }
}

/// The file font from Settings > Appearance, else the app's monospace.
pub(crate) fn file_font(cx: &App) -> (SharedString, f32) {
    let appearance = saved_workspace(cx).map(|workspace| &workspace.appearance);
    let family = appearance
        .and_then(|appearance| appearance.file_font_name.clone())
        .map_or_else(|| SharedString::from(MONOSPACED_FAMILY), SharedString::from);
    let size = appearance.map_or(12.0, |appearance| appearance.file_font_size as f32);
    (family, size)
}

fn new_find_field<V: 'static>(window: &mut Window, cx: &mut Context<V>) -> Entity<TextField> {
    let colors = find_field_colors(cx);
    cx.new(|cx| TextField::new(colors, window, cx).with_placeholder(t!("find-prompt").into()))
}

fn find_field_colors(cx: &App) -> TextFieldColors {
    let theme = cx.global::<Appearance>().theme;
    let color = |key| theme.interface_color(key, InterfaceSection::FindBar);
    TextFieldColors {
        text: color(InterfaceColorKey::FieldText),
        placeholder: color(InterfaceColorKey::FieldTextSecondary),
        selection: color(InterfaceColorKey::SelectionBackground),
    }
}
