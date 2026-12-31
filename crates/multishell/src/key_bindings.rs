//! Every key the app binds, of all its features, in the order GPUI needs them.

use gpui::App;
use multishell_core::model::settings::ShortcutOverrides;
use multishell_ui::components::{tab_stepping, text_field};
use multishell_ui::key_binding::{bind_keys_in, bind_keys_where};

use crate::project_actions::OfferedAction;
use crate::projects::remote_project_sheet;
use crate::terminal::unsafe_paste_sheet;
use crate::{
    files, files_panel, find, menus, quick_switcher, settings, shared_settings, tabs, terminal,
    worktrees,
};

/// Binds every key afresh. GPUI gives one bound both everywhere and in the focused view to the
/// later, so a field's and a file tab's own come last.
pub(crate) fn bind_keys(
    shortcuts: &ShortcutOverrides,
    actions: &[Vec<OfferedAction>],
    cx: &mut App,
) {
    cx.clear_key_bindings();
    bind_keys_where(None, tabs::show_tab_shortcuts(), cx);
    bind_keys_where(None, menus::shortcuts(shortcuts, actions), cx);
    bind_keys_in(
        menus::GREYED_KEY_CONTEXT,
        menus::greyed_shortcuts(shortcuts, actions),
        cx,
    );
    bind_keys_in(files::KEY_CONTEXT, files::shortcuts(shortcuts), cx);
    bind_keys_in(text_field::KEY_CONTEXT, text_field::shortcuts(), cx);
    bind_keys_in(terminal::FIND_KEY_CONTEXT, find::shortcuts(shortcuts), cx);
    bind_keys_in(
        terminal::FIND_FIELD_KEY_CONTEXT,
        find::field_shortcuts(),
        cx,
    );
    bind_keys_in(files::FIND_FIELD_KEY_CONTEXT, find::field_shortcuts(), cx);
    bind_keys_in(
        files_panel::SEARCH_KEY_CONTEXT,
        files_panel::search_shortcuts(),
        cx,
    );
    bind_keys_in(
        text_field::MULTI_LINE_KEY_CONTEXT,
        text_field::multi_line_shortcuts(),
        cx,
    );
    bind_keys_in(
        text_field::DRAFT_KEY_CONTEXT,
        text_field::draft_shortcuts(),
        cx,
    );
    bind_keys_in(quick_switcher::KEY_CONTEXT, quick_switcher::shortcuts(), cx);
    bind_keys_in(
        quick_switcher::FIELD_KEY_CONTEXT,
        quick_switcher::field_shortcuts(),
        cx,
    );
    bind_keys_in(
        shared_settings::KEY_CONTEXT,
        shared_settings::shortcuts(),
        cx,
    );
    bind_keys_in(
        worktrees::SHEET_KEY_CONTEXT,
        worktrees::sheet_shortcuts(),
        cx,
    );
    bind_keys_in(
        remote_project_sheet::KEY_CONTEXT,
        remote_project_sheet::shortcuts(),
        cx,
    );
    bind_keys_in(
        unsafe_paste_sheet::KEY_CONTEXT,
        unsafe_paste_sheet::shortcuts(),
        cx,
    );
    bind_keys_in(tab_stepping::KEY_CONTEXT, tab_stepping::shortcuts(), cx);
    #[cfg(target_os = "linux")]
    {
        use multishell_ui::components::drawn_alert;
        bind_keys_in(drawn_alert::KEY_CONTEXT, drawn_alert::shortcuts(), cx);
    }
    settings::bind_keys(cx);
}

#[cfg(test)]
pub(crate) fn bind_text_field_for_test(cx: &mut App) {
    bind_keys_in(text_field::KEY_CONTEXT, text_field::shortcuts(), cx);
}

/// A file or All changes tab's text field and find field.
#[cfg(test)]
pub(crate) fn bind_tab_fields_for_test(cx: &mut App) {
    bind_text_field_for_test(cx);
    bind_keys_in(files::FIND_FIELD_KEY_CONTEXT, find::field_shortcuts(), cx);
}

#[cfg(test)]
mod tests {
    use gpui::{Keystroke, OperatingSystem};
    use multishell_core::model::settings::ShortcutPlatform;
    use multishell_ui::components::drawn_alert;

    use super::*;

    const SYSTEMS: [(ShortcutPlatform, OperatingSystem); 2] = [
        (ShortcutPlatform::Mac, OperatingSystem::Mac),
        (ShortcutPlatform::Linux, OperatingSystem::Linux),
    ];

    #[test]
    fn every_shortcut_parses_on_macos_and_linux() {
        for (platform, os) in SYSTEMS {
            let defaults = ShortcutOverrides::on(platform);
            let shortcuts = tabs::show_tab_shortcuts()
                .into_iter()
                .chain(find::field_shortcuts())
                .chain(text_field::shortcuts())
                .chain(text_field::multi_line_shortcuts())
                .chain(text_field::draft_shortcuts())
                .chain(files_panel::search_shortcuts())
                .chain(quick_switcher::shortcuts())
                .chain(quick_switcher::field_shortcuts())
                .chain(shared_settings::shortcuts())
                .chain(worktrees::sheet_shortcuts())
                .chain(unsafe_paste_sheet::shortcuts())
                .chain(drawn_alert::shortcuts())
                .chain(remote_project_sheet::shortcuts())
                .chain(tab_stepping::shortcuts())
                .map(|(keys, _)| keys.to_owned())
                .chain(files::shortcuts(&defaults).into_iter().map(|it| it.0))
                .chain(menus::shortcuts(&defaults, &[]).into_iter().map(|it| it.0));
            for keys in shortcuts {
                assert!(
                    Keystroke::parse_with_os(&keys, os).is_ok(),
                    "{keys} on {os:?}"
                );
            }
        }
    }

    #[test]
    fn no_two_window_shortcuts_share_keys() {
        for (platform, os) in SYSTEMS {
            let defaults = ShortcutOverrides::on(platform);
            let mut keys: Vec<String> = tabs::show_tab_shortcuts()
                .into_iter()
                .map(|(keys, _)| keys.to_owned())
                .chain(menus::shortcuts(&defaults, &[]).into_iter().map(|it| it.0))
                .collect();
            let count = keys.len();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), count, "{os:?}");
        }
    }

    #[test]
    fn no_window_shortcut_on_linux_takes_a_control_letter_from_the_shell() {
        let linux = ShortcutOverrides::on(ShortcutPlatform::Linux);
        let tab_keys = tabs::show_tab_shortcuts()
            .into_iter()
            .map(|(keys, _)| keys.to_owned());
        let menu_keys = menus::shortcuts(&linux, &[])
            .into_iter()
            .map(|(keys, _)| keys);
        for keys in tab_keys.chain(menu_keys) {
            let keystroke = Keystroke::parse_with_os(&keys, OperatingSystem::Linux).unwrap();
            let modifiers = keystroke.modifiers;
            let is_bare_control_letter = modifiers.control
                && !modifiers.shift
                && !modifiers.alt
                && !modifiers.platform
                && keystroke.key.len() == 1
                && keystroke.key.chars().all(|c| c.is_ascii_alphabetic());
            assert!(!is_bare_control_letter, "{keys}");
        }
    }
}
