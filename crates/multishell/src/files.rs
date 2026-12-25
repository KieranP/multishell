//! File tabs and the All changes tab: a worktree's files read through its
//! host's daemon, drawn with their changes. See docs/design/files/file-tabs.md.

mod all_changes;
mod all_changes_view;
mod bar_menu;
mod bar_parts;
#[cfg(any(target_os = "linux", test))]
mod browser_page;
mod byte_size;
#[cfg(test)]
mod covered_window_tests;
mod diff;
mod diff_view;
mod drag_selecting;
mod file_changes;
mod file_reads;
mod file_tab;
mod file_tab_bar;
mod file_tab_cards;
mod file_tab_gutter;
mod file_tab_menus;
mod file_tab_page;
mod file_tab_scroll;
mod file_tab_selection;
mod file_tab_view;
mod image_copies;
#[cfg(test)]
mod layout_tests;
mod live_views;
mod notice;
mod page_images;
mod page_source;
mod path_words;
mod read_pace;
mod review;
mod rows_on_screen;
#[cfg(test)]
mod screen_reader_tests;
mod sideways_scroll;
mod text_keys;
mod text_measuring;
mod text_menu;
mod wheel_axis;

use gpui::{App, Font, font};
use multishell_core::model::settings::{ShortcutOverrides, ShortcutPlatform};
use multishell_git::ChangeKind;
use text_keys::window_keys;

#[cfg(test)]
pub(crate) use all_changes::cards::tests::open_composer_for_test as open_all_changes_composer_for_test;
pub(crate) use all_changes::{AllChangesTab, LitFileMoved, all_changes_scrolls};
pub(crate) use bar_parts::change_scope_segments;
#[cfg(target_os = "linux")]
pub(crate) use browser_page::keep_browser_pages;
pub(crate) use diff::change_steps::BarRefusal;
pub(crate) use diff::find_matches::LineMatch;
pub(crate) use file_changes::{FilesChanged, file_changes, hear_files_changed};
pub(crate) use file_reads::shown_scope;
pub(crate) use file_tab::{FileTab, GoTo};
#[cfg(test)]
pub(crate) use file_tab_cards::tests::open_composer_for_test;
pub(crate) use file_tab_scroll::file_tab_scrolls;
pub(crate) use path_words::{can_name_a_file, file_name, split_path};
pub(crate) use read_pace::ReadPace;
pub(crate) use review::{HostsReviewCards, UncommentableLines, comment_on_lines};

use multishell_ui::appearance::code_font;
use multishell_ui::components::text_field::{Copy, SelectAll};
use multishell_ui::key_binding::{OwnedShortcut, Shortcut};
use multishell_ui::theme::InterfaceColorKey;

use crate::find::{self, OpenFind};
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

pub(crate) fn change_letter(change: ChangeKind) -> &'static str {
    match change {
        ChangeKind::Added => "A",
        ChangeKind::Deleted => "D",
        ChangeKind::Modified => "M",
    }
}

/// The file font from Settings > Appearance, its signs joined as it has them,
/// else the app's monospace.
fn file_font(cx: &App) -> (Font, f32) {
    let appearance = saved_workspace(cx).map(|workspace| &workspace.appearance);
    let face = appearance
        .and_then(|appearance| appearance.file_font_name.clone())
        .map_or_else(code_font, font);
    let size = appearance.map_or(12.0, |appearance| appearance.file_font_size as f32);
    (face, size)
}

#[cfg(test)]
mod tests {
    use multishell_ui::appearance::EMBEDDED_FAMILY;

    use super::*;
    use crate::workspace_state::{change, set_store_for_test};

    #[test]
    fn a_change_is_lettered_as_git_letters_it() {
        assert_eq!(change_letter(ChangeKind::Added), "A");
        assert_eq!(change_letter(ChangeKind::Deleted), "D");
        assert_eq!(change_letter(ChangeKind::Modified), "M");
    }

    #[test]
    fn code_joins_signs_only_in_a_font_the_user_picked() {
        let (_folder, store) = crate::workspace::tests::store_with_one_project();
        let cx = gpui::TestAppContext::single();
        let joins_signs = |picked: Option<&str>| {
            cx.update(|cx| {
                change(cx, |store| store.set_file_font(picked, 12.0));
                file_font(cx).0.features.is_calt_enabled() != Some(false)
            })
        };
        cx.update(|cx| set_store_for_test(store, cx));

        assert!(!joins_signs(None));
        assert!(joins_signs(Some("Fira Code")));
        assert!(joins_signs(Some(EMBEDDED_FAMILY)));
    }
}
