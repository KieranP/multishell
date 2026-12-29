//! All Projects' Terminal page: the shell, and when a worktree opens one by itself.

use std::path::Path;
use std::rc::Rc;

use gpui::{AnyElement, App, Context, Window};
use multishell_core::integrations::shells::{CUSTOM_SHELL_ID, trimmed_custom_path};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_subprocess::executable::is_runnable_file;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::form::FormRow;

use crate::settings::choice_options::{login_shell, shell_options};
use crate::settings::host_tools::known_shells;
use crate::settings::page_controls::{FieldSpec, write_store};
use crate::settings::page_rows::{FoundChoices, SwitchSetting, saved, switch_row, titled};
use crate::settings::window::SettingsView;
use crate::words::t;

/// What the custom path's caption says: blank runs the login shell, and a
/// path with nothing executable would fail.
fn custom_shell_problem(
    path: &str,
    login_shell: &str,
    is_runnable: impl Fn(&Path) -> bool,
) -> Option<String> {
    match trimmed_custom_path(path) {
        None => Some(t!("shell-path-blank", shell = login_shell)),
        Some(path) if !is_runnable(Path::new(path)) => Some(t!("shell-path-not-executable")),
        Some(_) => None,
    }
}

pub(super) fn groups(
    view: &mut SettingsView,
    workspace: &SavedWorkspace,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let chosen = workspace.global_shell_id().map(str::to_owned);
    let mut rows = vec![
        FoundChoices {
            id: "terminal-default-shell",
            refresh_id: "terminal-refresh-shells",
            label: t!("terminal-default-shell"),
            info: t!("terminal-default-shell-info"),
            options: shell_options(chosen.as_deref(), known_shells(None, cx)),
            chosen: &chosen,
            write: Rc::new(|id: Option<String>, cx: &mut App| {
                write_store(|store| store.set_preferred_shell(id.as_deref()), cx);
            }),
        }
        .row(view, colors, cx),
    ];
    if chosen.as_deref() == Some(CUSTOM_SHELL_ID) {
        rows.push(
            view.field_row(
                "terminal-path",
                t!("terminal-path"),
                Some(t!("terminal-path-info")),
                FieldSpec::new(
                    |cx| saved(cx, |it| it.custom_shell_path.clone()),
                    |text, cx| write_store(|store| store.set_custom_shell_path(text), cx),
                )
                .placeholder(t!("terminal-path-prompt"))
                .monospaced(),
                window,
                cx,
            ),
        );
        let login_shell = login_shell(known_shells(None, cx));
        if let Some(problem) =
            custom_shell_problem(&workspace.custom_shell_path, &login_shell, is_runnable_file)
        {
            rows.push(FormRow::Caption(problem.into()));
        }
    }
    let first_terminal = vec![
        switch_row(
            SwitchSetting {
                id: "terminal-open-on-select",
                label: t!("terminal-open-on-select"),
                info: t!("terminal-open-on-select-info"),
                is_on: workspace.opens_terminal_on_select,
                is_enabled: true,
                write: |is_on, cx| {
                    write_store(|store| store.set_opens_terminal_on_select(is_on), cx)
                },
            },
            colors,
        ),
        switch_row(
            SwitchSetting {
                id: "terminal-open-on-create",
                label: t!("terminal-open-on-create"),
                info: t!("terminal-open-on-create-info"),
                is_on: workspace.opens_terminal_on_create,
                is_enabled: true,
                write: |is_on, cx| {
                    write_store(|store| store.set_opens_terminal_on_create(is_on), cx)
                },
            },
            colors,
        ),
    ];
    vec![
        titled(t!("terminal-section-new-tabs"), rows, colors),
        titled(
            t!("terminal-section-first-terminal"),
            first_terminal,
            colors,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_custom_shell_path_names_the_hosts_login_shell_and_a_missing_one_would_fail() {
        let login = "/opt/bin/fish";
        assert_eq!(
            custom_shell_problem("  ", login, |_| true),
            Some(t!("shell-path-blank", shell = "/opt/bin/fish"))
        );
        assert_eq!(
            custom_shell_problem("/nowhere/nu", login, |_| false),
            Some(t!("shell-path-not-executable"))
        );
        assert_eq!(custom_shell_problem("/bin/zsh", login, |_| true), None);
    }
}
