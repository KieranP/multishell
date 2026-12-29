//! All Projects > Agents > Agent hooks' last group: whether the `multishell`
//! command is installed on this machine, and the button that installs it.

use gpui::{AnyElement, Context, Window, prelude::*, px};
use multishell_platform::command_line_tool::{self, ToolInstall, ToolLinkState};
use multishell_ui::components::screen_reader::read_text;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::{SettingsButtonStyle, text_button};
use multishell_ui::components::settings_style::form::{ROW_TEXT_SIZE, labelled_row};

use super::page_rows::titled;
use super::window::SettingsView;
use crate::account_folders::state_paths;
use crate::dialogs::alert_words::{AlertWords, command_failure_words, something_went_wrong};
use crate::dialogs::alerts::alert_where_asked;
use crate::words::t;

/// The tool is this machine's, whichever host the page's hooks are on.
pub(super) fn read_command_line_tool(cx: &mut Context<SettingsView>) {
    cx.spawn(async move |view, cx| {
        let reading = cx
            .background_executor()
            .spawn(async { command_line_tool::tool_link_state() });
        let state = reading.await;
        let _closed = view.update(cx, |view, cx| {
            view.command_line_tool = Some(state);
            cx.notify();
        });
    })
    .detach();
}

/// Off the main thread, as it waits on the password prompt; a second click
/// meanwhile is ignored rather than raising a second prompt.
fn install_command_line_tool(
    view: &mut SettingsView,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) {
    if view.is_installing_command_line_tool {
        return;
    }
    view.is_installing_command_line_tool = true;
    let installing = cx.background_executor().spawn(async {
        let paths = state_paths()?;
        Some(command_line_tool::install_linked_to(&paths.helper_link()))
    });
    cx.spawn_in(window, async move |view, cx| {
        let outcome = installing.await;
        if let Some(words) = install_failure_alert(outcome) {
            alert_where_asked(cx.window_handle(), &words, cx);
        }
        let _closed = view.update(cx, |view, cx| {
            view.is_installing_command_line_tool = false;
            read_command_line_tool(cx);
        });
    })
    .detach();
}

/// `None` for `outcome` is an account with no home folder. A cancel says
/// nothing: the user chose it.
fn install_failure_alert(outcome: Option<ToolInstall>) -> Option<AlertWords> {
    let message = match outcome {
        None => t!("error-agent-hooks-no-home"),
        Some(ToolInstall::Failed(failure)) => command_failure_words(failure),
        Some(ToolInstall::Installed | ToolInstall::Cancelled) => return None,
    };
    Some(something_went_wrong(message))
}

/// Status and button wait for the read, so an installed tool never flashes
/// Install CLI… as the page opens.
pub(super) fn command_line_tool(
    state: Option<ToolLinkState>,
    colors: SettingsColors,
    cx: &mut Context<SettingsView>,
) -> AnyElement {
    let controls = match state {
        None => Vec::new(),
        Some(state) => {
            let status = read_text("status", command_line_tool_status(state))
                .text_size(px(ROW_TEXT_SIZE))
                .text_color(match state {
                    ToolLinkState::Conflicting => colors.warning,
                    ToolLinkState::Free | ToolLinkState::Installed => colors.secondary_text,
                })
                .into_any_element();
            let install = (state == ToolLinkState::Free).then(|| {
                text_button(
                    "agents-install-helper",
                    t!("agents-install-helper"),
                    SettingsButtonStyle::Plain,
                    true,
                    colors,
                )
                .on_click(cx.listener(|view, _, window, cx| {
                    install_command_line_tool(view, window, cx);
                }))
                .into_any_element()
            });
            std::iter::once(status).chain(install).collect()
        }
    };
    let row = labelled_row(
        "agents-helper",
        t!("agents-helper-label"),
        Some(command_line_tool_info(state).into()),
        controls,
        colors,
    );
    titled(t!("agents-command-line-tool"), vec![row], colors)
}

fn command_line_tool_status(state: ToolLinkState) -> String {
    match state {
        ToolLinkState::Free => t!("agents-not-installed"),
        ToolLinkState::Installed => t!("agents-helper-installed"),
        ToolLinkState::Conflicting => t!("agents-helper-conflict"),
    }
}

fn command_line_tool_info(state: Option<ToolLinkState>) -> String {
    match state {
        Some(ToolLinkState::Conflicting) => t!("agents-helper-conflict-info"),
        _ => t!("agents-helper-info"),
    }
}

#[cfg(test)]
mod tests {
    use multishell_platform::CommandFailure;
    use multishell_subprocess::program_exit::ProgramExit;

    use super::*;

    #[test]
    fn a_failed_install_raises_an_alert_in_the_systems_words_and_a_cancel_raises_none() {
        let alert = |failure| install_failure_alert(Some(ToolInstall::Failed(failure)));
        let titled = |message: &str| {
            Some(AlertWords::new(
                "Something went wrong".to_owned(),
                message.to_owned(),
            ))
        };
        assert_eq!(
            alert(CommandFailure::Said("ln: Permission denied".to_owned())),
            titled("ln: Permission denied")
        );
        assert_eq!(
            alert(CommandFailure::NotStarted(13)),
            titled("Permission denied.")
        );
        assert_eq!(
            alert(CommandFailure::Ended(ProgramExit::Code(3))),
            titled("Exit status 3.")
        );
        assert_eq!(
            install_failure_alert(None),
            titled(&t!("error-agent-hooks-no-home"))
        );
        assert_eq!(install_failure_alert(Some(ToolInstall::Cancelled)), None);
        assert_eq!(install_failure_alert(Some(ToolInstall::Installed)), None);
    }

    #[test]
    fn the_tool_says_where_it_is_installed_or_that_it_is_not() {
        assert_eq!(
            command_line_tool_status(ToolLinkState::Installed),
            "Installed in /usr/local/bin"
        );
        assert_eq!(
            command_line_tool_status(ToolLinkState::Free),
            "Not installed"
        );
    }

    #[test]
    fn another_program_in_the_tools_place_is_a_conflict_whose_info_says_what_to_do() {
        let state = ToolLinkState::Conflicting;
        assert_eq!(
            command_line_tool_status(state),
            "Conflict in /usr/local/bin"
        );
        let info = command_line_tool_info(Some(state));
        assert!(info.contains("/usr/local/bin/multishell"), "{info}");
        assert!(info.contains("Move or delete it"), "{info}");
    }
}
