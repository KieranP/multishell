//! All Projects > Agents > Agent hooks: a row per agent this machine has or
//! whose hooks are still installed, read from and changed by its daemon.

use std::path::Path;

use gpui::{
    AnyElement, ClipboardItem, Context, PromptLevel, SharedString, Window, div, prelude::*, px,
};
use multishell_core::shared::agents::agent;
use multishell_daemon::agent_hooks::{
    AgentHookChange, AgentHookFile, AgentHookIntegration, AgentHookRefusal, InstallState,
    integration,
};
use multishell_daemon::{ClientError, RequestFailure};

use super::colors::SettingsColors;
use super::controls::{glyph_slot, path_text, symbol_button, text_button};
use super::form::{
    CONTROL_SPACING, CONTROL_TEXT_SIZE, FormRow, ROW_SPACING, group, label_with_info, labeled,
};
use super::location::SettingsSection;
use super::window::SettingsView;
use crate::agent_launch::known_agents;
use crate::app::log_error;
use crate::components::popover::Popover;
use crate::hosts::Hosts;
use crate::icons::Icon;
use crate::platform::command_line_tool::{self, TOOL_LINK, ToolInstall};
use crate::terminal::MONOSPACED_FAMILY;
use crate::words::t;
use crate::workspace::abbreviated_path;

/// Swift's snippet popover: 420 pt wide with its padding, the lines in a
/// 240 pt scroll at 10 pt.
const SNIPPET_WIDTH: f32 = 396.0;
const SNIPPET_PADDING: f32 = 12.0;
const SNIPPET_SPACING: f32 = 8.0;
const SNIPPET_HEIGHT: f32 = 240.0;
const SNIPPET_TEXT_SIZE: f32 = 10.0;

/// What a row's button does to the agent's file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HookAction {
    Update,
    Remove,
    Add,
}

impl HookAction {
    fn change(self) -> AgentHookChange {
        match self {
            HookAction::Update | HookAction::Add => AgentHookChange::Install,
            HookAction::Remove => AgentHookChange::Remove,
        }
    }
}

/// One agent's line on the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct AgentHooksRow {
    pub(super) id: &'static str,
    pub(super) name: String,
    /// The file the hooks go in, home as `~`.
    pub(super) display_path: String,
    is_installed: bool,
    /// An older build's hooks, which Add would write over: offered as Update.
    is_stale: bool,
    pub(super) info: String,
    /// What Show's popover holds: JSON for every agent but OpenCode's plugin.
    pub(super) contents_label: String,
    /// The file as the host would write it.
    pub(super) snippet: String,
}

impl AgentHooksRow {
    pub(super) fn status_label(&self) -> String {
        if self.is_installed {
            t!(
                "agent-hooks-installed-in",
                path = self.display_path.as_str()
            )
        } else {
            t!("agents-not-installed")
        }
    }

    /// The buttons in fixed slots, an empty one `None`, so every row's
    /// buttons sit in the same columns.
    pub(super) fn action_slots(&self) -> [Option<HookAction>; 2] {
        if !self.is_installed {
            return [None, Some(HookAction::Add)];
        }
        [
            self.is_stale.then_some(HookAction::Update),
            Some(HookAction::Remove),
        ]
    }
}

/// A row for each agent on the host's PATH and each whose hooks are still in
/// its file, so leftovers can be taken out; in the order the host lists them.
pub(super) fn rows(
    agents_on_path: &[String],
    files: &[AgentHookFile],
    home: Option<&Path>,
) -> Vec<AgentHooksRow> {
    files
        .iter()
        .filter_map(|file| {
            let integration = integration(&file.agent)?;
            let is_installed = file.state != InstallState::Absent;
            let is_on_path = agents_on_path.contains(&file.agent);
            if !is_installed && !is_on_path {
                return None;
            }
            let name = agent(integration.id).map_or(integration.id, |it| it.name);
            let display_path = abbreviated_path(&file.file, home);
            Some(AgentHooksRow {
                id: integration.id,
                name: name.to_owned(),
                info: info(integration, name, &display_path),
                display_path,
                is_installed,
                is_stale: file.state == InstallState::Stale,
                contents_label: if integration.is_plugin() {
                    t!("agent-hooks-plugin")
                } else {
                    t!("agent-hooks-json")
                },
                snippet: file.snippet.clone(),
            })
        })
        .collect()
}

fn info(integration: &AgentHookIntegration, name: &str, display_path: &str) -> String {
    let mut sentences = vec![if integration.reports_waiting() {
        t!("agent-hooks-reports", agent = name)
    } else {
        t!("agent-hooks-reports-no-waiting", agent = name)
    }];
    sentences.push(if integration.is_ours_alone() {
        t!("agent-hooks-ours-alone", path = display_path)
    } else {
        t!("agent-hooks-shared", path = display_path)
    });
    if let Some(command) = integration.trust_command {
        sentences.push(t!("agent-hooks-trust", command = command, agent = name));
    }
    sentences.join(" ")
}

/// The alert's title and message for a change the host refused.
pub(super) fn refusal_alert(refusal: &AgentHookRefusal, home: Option<&Path>) -> (String, String) {
    let shown = |file: &Path| abbreviated_path(file, home);
    match refusal {
        AgentHookRefusal::NotPlainJson { file } => (
            t!("error-unparsable-settings-title"),
            t!("error-unparsable-settings-message", path = shown(file)),
        ),
        AgentHookRefusal::NotAnObject { file } => (
            t!("error-settings-shape-title"),
            t!("error-settings-shape-message", path = shown(file)),
        ),
        AgentHookRefusal::UnrecognisedSection { file, section } => (
            t!("error-unknown-hooks-title"),
            t!(
                "error-unknown-hooks-section-message",
                path = shown(file),
                section = section.as_str()
            ),
        ),
        AgentHookRefusal::UnrecognisedEntries {
            file,
            section,
            event,
        } => (
            t!("error-unknown-hooks-title"),
            t!(
                "error-unknown-hooks-message",
                path = shown(file),
                section = section.as_str(),
                event = event.as_str()
            ),
        ),
        AgentHookRefusal::Unwritten { file, reason } => (
            t!("error-agent-hooks-unchanged-title"),
            t!(
                "error-agent-hooks-unwritten",
                path = shown(file),
                reason = reason.as_str()
            ),
        ),
        AgentHookRefusal::UnknownAgent(id) => (
            t!("error-agent-hooks-unchanged-title"),
            t!("error-agent-hooks-unknown-agent", agent = id.as_str()),
        ),
        AgentHookRefusal::NoHelperLink => (
            t!("error-agent-hooks-unchanged-title"),
            t!("error-agent-hooks-no-home"),
        ),
    }
}

/// Reads the files afresh as the page opens, as an agent may have been
/// installed or a file edited since.
pub(super) fn page_opened(section: SettingsSection, cx: &mut Context<SettingsView>) {
    if section != SettingsSection::AgentHooks {
        return;
    }
    read_command_line_tool(cx);
    let Some(client) = Hosts::client(None, cx) else {
        return;
    };
    let reading = client.read_agent_hooks();
    cx.spawn(async move |view, cx| {
        let files = match reading.await {
            Ok(files) => files,
            Err(error) => {
                log_error("reading the agents' hook files", &error);
                return;
            }
        };
        let _closed = view.update(cx, |view, cx| {
            view.agent_hook_files = files;
            cx.notify();
        });
    })
    .detach();
}

fn change(
    agent: &'static str,
    action: HookAction,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) {
    let Some(client) = Hosts::client(None, cx) else {
        return;
    };
    let changing = client.change_agent_hooks(agent.to_owned(), action.change());
    cx.spawn_in(window, async move |view, cx| {
        let answer = changing.await;
        let _closed = view.update_in(cx, |view, window, cx| {
            match answer {
                Ok(files) => view.agent_hook_files = files,
                Err(ClientError::Refused(RequestFailure::AgentHooks(refusal))) => {
                    let (title, message) = refusal_alert(&refusal, home().as_deref());
                    let ok = t!("action-ok");
                    drop(window.prompt(
                        PromptLevel::Critical,
                        &title,
                        Some(&message),
                        &[ok.as_str()],
                        cx,
                    ));
                    page_opened(SettingsSection::AgentHooks, cx);
                }
                Err(error) => log_error("changing an agent's hooks", &error),
            }
            cx.notify();
        });
    })
    .detach();
}

/// The tool is this machine's, whichever host the page's hooks are on.
fn read_command_line_tool(cx: &mut Context<SettingsView>) {
    cx.spawn(async move |view, cx| {
        let is_installed = cx
            .background_executor()
            .spawn(async { command_line_tool::is_installed(Path::new(TOOL_LINK)) })
            .await;
        let _closed = view.update(cx, |view, cx| {
            view.is_command_line_tool_installed = Some(is_installed);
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
    let installing = cx
        .background_executor()
        .spawn(async { command_line_tool::install_for_this_build() });
    cx.spawn_in(window, async move |view, cx| {
        let outcome = installing.await;
        let _closed = view.update_in(cx, |view, window, cx| {
            view.is_installing_command_line_tool = false;
            if let Some((title, message)) = install_failure_alert(&outcome) {
                let ok = t!("action-ok");
                drop(window.prompt(
                    PromptLevel::Critical,
                    &title,
                    Some(&message),
                    &[ok.as_str()],
                    cx,
                ));
            }
            read_command_line_tool(cx);
        });
    })
    .detach();
}

/// A cancel says nothing: the user chose it.
fn install_failure_alert(outcome: &ToolInstall) -> Option<(String, String)> {
    match outcome {
        ToolInstall::Failed(words) => Some((t!("error-something-went-wrong"), words.clone())),
        ToolInstall::Installed | ToolInstall::Cancelled => None,
    }
}

/// This machine's home, where the local daemon's login shell finds the files.
fn home() -> Option<std::path::PathBuf> {
    std::env::home_dir()
}

pub(super) fn groups(
    view: &SettingsView,
    colors: SettingsColors,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let agents_on_path = known_agents(None, cx)
        .map(|it| it.installed.clone())
        .unwrap_or_default();
    let rows = rows(&agents_on_path, &view.agent_hook_files, home().as_deref());
    let mut groups = Vec::new();
    if !rows.is_empty() {
        let hook_rows = rows.iter().map(|row| hook_row(row, colors, cx)).collect();
        groups.push(group(
            Some(t!("agents-hooks-section").into()),
            hook_rows,
            colors,
        ));
    }
    groups.push(command_line_tool(
        view.is_command_line_tool_installed,
        colors,
        cx,
    ));
    groups
}

/// Not a labeled row, whose controls stop at a field's width: the status
/// takes all the room the buttons leave.
fn hook_row(
    row: &AgentHooksRow,
    colors: SettingsColors,
    cx: &mut Context<SettingsView>,
) -> FormRow {
    let slots = row.action_slots().into_iter().map(|slot| match slot {
        Some(action) => action_button(row, action, colors, cx),
        None => glyph_slot(),
    });
    let show = show_button(row, colors);
    FormRow::Row(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(ROW_SPACING))
            .child(label_with_info(
                row.id,
                row.name.clone().into(),
                Some(row.info.clone().into()),
                colors,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(CONTROL_SPACING))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis_start()
                            .text_right()
                            .text_size(px(CONTROL_TEXT_SIZE))
                            .text_color(colors.secondary_text)
                            .child(row.status_label()),
                    )
                    .children(slots)
                    .child(show),
            )
            .into_any_element(),
    )
}

/// A popover, not the page: Swift found the file shown inline added 166 pt
/// a row.
fn show_button(row: &AgentHooksRow, colors: SettingsColors) -> AnyElement {
    let agent = row.id;
    let trigger = symbol_button(
        SharedString::from(format!("agent-hooks-show-{agent}")),
        Icon::DocumentMagnifyingGlass,
        t!("agents-show-help", contents = row.contents_label.as_str()),
        colors,
    )
    .debug_selector(move || format!("agent-hooks-show-{agent}"))
    .cursor_pointer();
    Popover::new(
        format!("agent-hooks-show-{agent}-popover"),
        trigger,
        snippet_card(row, colors),
        colors.popover(),
    )
    .sized(SNIPPET_WIDTH, SNIPPET_PADDING)
    .into_any_element()
}

/// Where the file goes, Copy, and the lines themselves, scrolled.
fn snippet_card(row: &AgentHooksRow, colors: SettingsColors) -> AnyElement {
    let (agent, snippet) = (row.id, row.snippet.clone());
    let copy = text_button(
        SharedString::from(format!("agent-hooks-copy-{agent}")),
        t!("action-copy"),
        false,
        true,
        colors,
    )
    .debug_selector(move || format!("agent-hooks-copy-{agent}"))
    .cursor_pointer()
    .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(snippet.clone())));
    div()
        .flex()
        .flex_col()
        .gap(px(SNIPPET_SPACING))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(SNIPPET_SPACING))
                .child(path_text(row.display_path.clone().into(), colors))
                .child(copy),
        )
        .child(
            div()
                .id(SharedString::from(format!("agent-hooks-snippet-{agent}")))
                .h(px(SNIPPET_HEIGHT))
                .overflow_y_scroll()
                .font_family(MONOSPACED_FAMILY)
                .text_size(px(SNIPPET_TEXT_SIZE))
                .child(row.snippet.clone()),
        )
        .into_any_element()
}

fn action_button(
    row: &AgentHooksRow,
    action: HookAction,
    colors: SettingsColors,
    cx: &mut Context<SettingsView>,
) -> AnyElement {
    let path = row.display_path.as_str();
    let (word, icon, help) = match action {
        HookAction::Update => (
            "update",
            Icon::ArrowUpCircle,
            t!("agents-update-help", path = path),
        ),
        HookAction::Remove => (
            "remove",
            Icon::MinusCircle,
            t!("agents-remove-help", path = path),
        ),
        HookAction::Add => ("add", Icon::PlusCircle, t!("agents-add-help", path = path)),
    };
    let agent = row.id;
    symbol_button(
        SharedString::from(format!("agent-hooks-{word}-{agent}")),
        icon,
        help,
        colors,
    )
    .cursor_pointer()
    .on_click(cx.listener(move |_, _, window, cx| change(agent, action, window, cx)))
    .into_any_element()
}

/// Status and button wait for the read, so an installed tool never flashes
/// Install CLI… as the page opens.
fn command_line_tool(
    is_installed: Option<bool>,
    colors: SettingsColors,
    cx: &mut Context<SettingsView>,
) -> AnyElement {
    let controls = match is_installed {
        None => Vec::new(),
        Some(is_installed) => {
            let status = div()
                .text_size(px(CONTROL_TEXT_SIZE))
                .text_color(colors.secondary_text)
                .child(command_line_tool_status(is_installed))
                .into_any_element();
            let install = (!is_installed).then(|| {
                text_button(
                    "agents-install-helper",
                    t!("agents-install-helper"),
                    false,
                    true,
                    colors,
                )
                .cursor_pointer()
                .on_click(cx.listener(|view, _, window, cx| {
                    install_command_line_tool(view, window, cx);
                }))
                .into_any_element()
            });
            std::iter::once(status).chain(install).collect()
        }
    };
    let row = labeled(
        "agents-helper",
        t!("agents-helper-label"),
        Some(t!("agents-helper-info").into()),
        controls,
        colors,
    );
    group(
        Some(t!("agents-command-line-tool").into()),
        vec![row],
        colors,
    )
}

fn command_line_tool_status(is_installed: bool) -> String {
    if is_installed {
        t!("agents-helper-installed")
    } else {
        t!("agents-not-installed")
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use multishell_daemon::agent_hooks::integrations;

    use super::*;

    const HOME: &str = "/Users/me";

    fn files(states: &[(&str, InstallState)]) -> Vec<AgentHookFile> {
        integrations()
            .map(|integration| AgentHookFile {
                agent: integration.id.to_owned(),
                file: PathBuf::from(HOME).join(match integration.id {
                    "claude" => ".claude/settings.json",
                    "codex" => ".codex/hooks.json",
                    "copilot" => ".copilot/hooks/multishell.json",
                    _ => ".agent/hooks.json",
                }),
                state: states
                    .iter()
                    .find(|(id, _)| *id == integration.id)
                    .map_or(InstallState::Absent, |(_, state)| *state),
                snippet: format!("{} as written", integration.id),
            })
            .collect()
    }

    fn on_path(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|it| (*it).to_owned()).collect()
    }

    fn row<'a>(rows: &'a [AgentHooksRow], id: &str) -> &'a AgentHooksRow {
        rows.iter().find(|row| row.id == id).unwrap()
    }

    fn home() -> Option<&'static Path> {
        Some(Path::new(HOME))
    }

    #[test]
    fn rows_are_for_the_agents_here_and_the_hooks_left_behind_in_catalogue_order() {
        let rows = rows(
            &on_path(&["claude", "gemini", "nonesuch"]),
            &files(&[("codex", InstallState::Current)]),
            home(),
        );
        let ids: Vec<&str> = rows.iter().map(|row| row.id).collect();
        assert_eq!(ids, ["claude", "codex", "gemini"]);
        assert!(row(&rows, "codex").is_installed);
        assert!(!row(&rows, "claude").is_installed);
    }

    #[test]
    fn a_row_whose_hooks_an_older_build_wrote_offers_an_update() {
        let rows = rows(
            &on_path(&["claude", "codex"]),
            &files(&[
                ("claude", InstallState::Current),
                ("codex", InstallState::Stale),
            ]),
            home(),
        );
        assert!(row(&rows, "codex").is_stale);
        assert!(!row(&rows, "claude").is_stale);
    }

    #[test]
    fn each_row_names_its_file_and_what_writing_it_does() {
        let rows = rows(
            &on_path(&["claude", "codex", "copilot", "opencode"]),
            &files(&[]),
            home(),
        );
        let claude = row(&rows, "claude");
        assert_eq!(claude.display_path, "~/.claude/settings.json");
        assert!(
            claude
                .info
                .contains("Other hooks in ~/.claude/settings.json stay")
        );
        assert!(row(&rows, "copilot").info.contains("Multishell's own file"));
        assert!(
            row(&rows, "codex")
                .info
                .contains("/hooks in Codex once to trust Multishell's")
        );
        assert!(!claude.info.contains("/hooks in Codex"));
        assert_eq!(claude.contents_label, "JSON");
        assert_eq!(row(&rows, "opencode").contents_label, "Plugin");
        assert_eq!(claude.snippet, "claude as written");
        for row in &rows {
            assert!(row.info.contains(&row.name), "{}", row.id);
        }
    }

    #[test]
    fn only_an_agent_whose_hooks_report_waiting_is_said_to_report_it() {
        let rows = rows(
            &on_path(&["claude", "antigravity", "opencode"]),
            &files(&[]),
            home(),
        );
        let says_waiting: Vec<(&str, bool)> = rows
            .iter()
            .map(|row| (row.id, row.info.contains("Waiting")))
            .collect();
        assert_eq!(
            says_waiting,
            [("claude", true), ("antigravity", false), ("opencode", true)]
        );
    }

    #[test]
    fn a_row_says_where_its_hooks_are_and_offers_what_its_state_allows() {
        let rows = rows(
            &on_path(&["claude", "codex", "gemini"]),
            &files(&[
                ("claude", InstallState::Current),
                ("codex", InstallState::Stale),
            ]),
            home(),
        );
        let (current, stale, absent) = (
            row(&rows, "claude"),
            row(&rows, "codex"),
            row(&rows, "gemini"),
        );
        assert_eq!(
            current.status_label(),
            "Installed in ~/.claude/settings.json"
        );
        assert_eq!(absent.status_label(), "Not installed");
        assert_eq!(current.action_slots(), [None, Some(HookAction::Remove)]);
        assert_eq!(
            stale.action_slots(),
            [Some(HookAction::Update), Some(HookAction::Remove)]
        );
        assert_eq!(absent.action_slots(), [None, Some(HookAction::Add)]);
    }

    #[test]
    fn every_rows_info_fits_two_hundred_characters() {
        let every: Vec<String> = integrations().map(|it| it.id.to_owned()).collect();
        let rows = rows(&every, &files(&[]), home());
        assert_eq!(rows.len(), every.len());
        for row in &rows {
            let count = row.info.chars().count();
            assert!(count <= 200, "{} is {count} characters", row.id);
        }
    }

    #[test]
    fn update_and_add_install_and_remove_removes() {
        assert_eq!(HookAction::Update.change(), AgentHookChange::Install);
        assert_eq!(HookAction::Add.change(), AgentHookChange::Install);
        assert_eq!(HookAction::Remove.change(), AgentHookChange::Remove);
    }

    #[test]
    fn a_failed_install_raises_an_alert_in_the_systems_words_and_a_cancel_raises_none() {
        let failed = ToolInstall::Failed("ln: Permission denied".to_owned());
        assert_eq!(
            install_failure_alert(&failed),
            Some((
                "Something went wrong".to_owned(),
                "ln: Permission denied".to_owned()
            ))
        );
        assert_eq!(install_failure_alert(&ToolInstall::Cancelled), None);
        assert_eq!(install_failure_alert(&ToolInstall::Installed), None);
    }

    #[test]
    fn the_tool_says_where_it_is_installed_or_that_it_is_not() {
        assert_eq!(
            command_line_tool_status(true),
            "Installed in /usr/local/bin"
        );
        assert_eq!(command_line_tool_status(false), "Not installed");
    }

    #[test]
    fn a_file_refused_for_what_it_holds_points_at_show_to_add_the_hooks_by_hand() {
        let file = PathBuf::from("/Users/me/.gemini/settings.json");
        let section = "hooks".to_owned();
        let by_hand = [
            AgentHookRefusal::NotPlainJson { file: file.clone() },
            AgentHookRefusal::NotAnObject { file: file.clone() },
            AgentHookRefusal::UnrecognisedSection {
                file: file.clone(),
                section: section.clone(),
            },
            AgentHookRefusal::UnrecognisedEntries {
                file: file.clone(),
                section,
                event: "BeforeTool".to_owned(),
            },
        ];
        for refusal in &by_hand {
            let (_, message) = refusal_alert(refusal, home());
            assert!(
                message.contains("document button beside the agent"),
                "{message}"
            );
        }
        let unwritten = AgentHookRefusal::Unwritten {
            file,
            reason: "Permission denied".to_owned(),
        };
        let (_, message) = refusal_alert(&unwritten, home());
        assert!(!message.contains("document button"), "{message}");
    }

    #[test]
    fn a_refused_file_is_named_with_home_as_a_tilde() {
        let refusal = AgentHookRefusal::UnrecognisedEntries {
            file: PathBuf::from("/Users/me/.codex/hooks.json"),
            section: "hooks".to_owned(),
            event: "Stop".to_owned(),
        };
        let (title, message) = refusal_alert(&refusal, home());
        assert_eq!(title, t!("error-unknown-hooks-title"));
        assert!(
            message.starts_with("~/.codex/hooks.json holds something under hooks.Stop"),
            "{message}"
        );
    }
}
