//! File tabs and the All changes tab: a worktree's files read through its
//! host's daemon, drawn with their changes. See docs/design/files/file-tabs.md.

mod all_changes;
mod bar_menu;
mod bar_options;
mod bar_parts;
mod bar_refusal;
mod byte_size;
mod change_letter;
#[cfg(test)]
mod covered_window_tests;
mod diff;
mod diff_view;
mod drag_selecting;
mod file_changes;
mod file_reads;
mod file_tab;
mod image_copies;
#[cfg(test)]
mod layout_tests;
mod live_views;
mod notice;
mod path_words;
mod read_pace;
mod review;
mod row_colors;
mod rows_on_screen;
#[cfg(test)]
mod screen_reader_tests;
mod shortcuts;
mod sideways_scroll;
mod text_measuring;
mod text_menu;
mod wheel_axis;

use diff_view::row_height;
use gpui::{App, Font, font};
use multishell_core::model::settings::{DEFAULT_FILE_FONT_SIZE, SavedAppearance};

#[cfg(test)]
pub(crate) use all_changes::cards::tests::open_composer_for_test as open_all_changes_composer_for_test;
pub(crate) use all_changes::{AllChangesTab, LitFileMoved, all_changes_scrolls};
pub(crate) use bar_options::switch_segments;
pub(crate) use bar_refusal::BarRefusal;
pub(crate) use change_letter::{change_color_key, change_letter_side, change_letter_square};
pub(crate) use diff::find_matches::LineMatch;
pub(crate) use file_changes::{FilesChanged, file_changes, hear_files_changed, one_spelling};
pub(crate) use file_reads::shown_scope;
#[cfg(target_os = "linux")]
pub(crate) use file_tab::keep_browser_pages;
#[cfg(test)]
pub(crate) use file_tab::open_composer_for_test;
pub(crate) use file_tab::{FileTab, GoTo, file_tab_scrolls};
pub(crate) use path_words::{can_name_a_file, file_name, path_inside, split_path};
pub(crate) use read_pace::ReadPace;
pub(crate) use review::{HostsReviewCards, UncommentableLines, comment_on_lines};
pub(crate) use shortcuts::{FIND_FIELD_KEY_CONTEXT, KEY_CONTEXT, shortcuts};

use multishell_ui::fonts::code_font;

use crate::workspace_state::saved_workspace;

/// The file font from Settings > Appearance, its signs joined as it has them,
/// else the app's monospace.
fn file_font(cx: &App) -> (Font, f32) {
    let appearance = saved_workspace(cx).map(|workspace| &workspace.appearance);
    let face = appearance
        .and_then(|appearance| appearance.file_font_name.clone())
        .map_or_else(code_font, font);
    (face, file_font_size(appearance))
}

fn file_font_size(appearance: Option<&SavedAppearance>) -> f32 {
    appearance.map_or(DEFAULT_FILE_FONT_SIZE, |it| it.file_font_size) as f32
}

/// How tall a file's row is drawn in the file font.
fn file_row_height(cx: &App) -> f32 {
    let appearance = saved_workspace(cx).map(|workspace| &workspace.appearance);
    row_height(file_font_size(appearance))
}

#[cfg(test)]
mod tests {
    use multishell_ui::fonts::EMBEDDED_FAMILY;

    use super::*;
    use crate::workspace_state::{change, set_store_for_test};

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
