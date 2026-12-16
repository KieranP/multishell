//! File tabs and the All changes tab: a worktree's files read through its
//! host's daemon, drawn with their changes. See Docs/design/files/file-tabs.md.

mod all_changes;
mod all_changes_view;
mod bar_menu;
#[cfg(any(target_os = "linux", test))]
mod browser_page;
mod change_anchor;
mod change_steps;
mod diff_rows;
mod diff_view;
mod file_changes;
mod file_tab;
mod file_tab_bar;
mod file_tab_cards;
mod file_tab_gutter;
mod file_tab_menus;
mod file_tab_page;
mod file_tab_scroll;
mod file_tab_selection;
mod file_tab_view;
mod find_matches;
mod image_copies;
#[cfg(test)]
mod layout_tests;
mod notice;
#[cfg_attr(
    not(any(target_os = "linux", test)),
    expect(dead_code, reason = "waits for the Mac's web view")
)]
mod page_source;
mod review;
mod row_gaps;
#[cfg(test)]
mod screen_reader_tests;
mod scroll_place;
mod side_spans;
mod sideways_scroll;
mod text_keys;
mod text_menu;
mod text_selection;
mod wheel_axis;
mod word_diff;

use gpui::{App, SharedString};
use multishell_core::model::settings::{ShortcutOverrides, ShortcutPlatform};
use multishell_daemon::ChangeKind;

#[cfg(test)]
pub(crate) use all_changes::cards::tests::open_composer_for_test as open_all_changes_composer_for_test;
pub(crate) use all_changes::{AllChangesTab, LitFileMoved};
#[cfg(target_os = "linux")]
pub(crate) use browser_page::keep_browser_pages;
pub(crate) use change_steps::BarRefusal;
pub(crate) use file_changes::{FilesChanged, hear_files_changed};
pub(crate) use file_tab::{FileTab, GoTo, shown_scope};
#[cfg(test)]
pub(crate) use file_tab_cards::tests::open_composer_for_test;
pub(crate) use file_tab_scroll::file_tab_scrolls;
pub(crate) use file_tab_view::change_scope_segments;
pub(crate) use find_matches::LineMatch;
pub(crate) use review::{HostsReviewCards, UncommentableLines, comment_on_lines};

use crate::app::{OwnedShortcut, Shortcut, window_keys};
use crate::appearance::MONOSPACED_FAMILY;
use crate::components::text_field::{Copy, SelectAll};
use crate::find::{self, OpenFind};
use crate::theme::InterfaceColorKey;
use crate::workspace_state::saved_workspace;

pub(crate) const KEY_CONTEXT: &str = "FileTab";
/// The find field over a file or All changes tab.
pub(crate) const FIND_FIELD_KEY_CONTEXT: &str = "FileTab > TextField";

/// A file tab holds no shell, so Ctrl and a letter are free off macOS, where
/// Ctrl+F finds as well as the menu's keys.
pub(crate) fn shortcuts(shortcuts: &ShortcutOverrides) -> Vec<OwnedShortcut> {
    let platform = shortcuts.platform();
    let mut own: Vec<Shortcut> = vec![
        (window_keys(platform, "cmd-c", "ctrl-c"), Box::new(Copy)),
        (
            window_keys(platform, "cmd-a", "ctrl-a"),
            Box::new(SelectAll),
        ),
    ];
    if platform == ShortcutPlatform::Linux {
        own.push(("ctrl-f", Box::new(OpenFind)));
    }
    own.extend(text_keys::shortcuts(platform));
    let mut all = find::shortcuts(shortcuts);
    all.extend(
        own.into_iter()
            .map(|(keys, action)| (keys.to_owned(), action)),
    );
    all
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
