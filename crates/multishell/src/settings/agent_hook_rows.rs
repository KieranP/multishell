//! What the Agent hooks page says: a row for each agent, and the alert for a change not made.

use std::path::Path;

use multishell_core::integrations::agents::agent;
use multishell_daemon::agent_hooks::{
    AgentHookChange, AgentHookFile, AgentHookIntegration, AgentHookRefusal, InstallState,
    integration,
};
use multishell_daemon::{ClientError, RequestFailure};

use crate::abbreviated_path::abbreviated_path;
use crate::dialogs::alert_words::AlertWords;
use crate::words::t;

/// What a row's button does to the agent's file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HookAction {
    Update,
    Remove,
    Add,
}

impl HookAction {
    pub(super) fn change(self) -> AgentHookChange {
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

/// The alert for a change that was not made.
pub(super) fn failure_alert(error: &ClientError, home: Option<&Path>) -> AlertWords {
    match error {
        ClientError::Refused(RequestFailure::AgentHooks(refusal)) => refusal_alert(refusal, home),
        _ => AlertWords::new(t!("error-agent-hooks-unchanged-title"), error.to_string()),
    }
}

/// The alert for a change the host refused.
fn refusal_alert(refusal: &AgentHookRefusal, home: Option<&Path>) -> AlertWords {
    let shown = |file: &Path| abbreviated_path(file, home);
    match refusal {
        AgentHookRefusal::NotPlainJson { file } => AlertWords::new(
            t!("error-unparsable-settings-title"),
            t!("error-unparsable-settings-message", path = shown(file)),
        ),
        AgentHookRefusal::NotAnObject { file } => AlertWords::new(
            t!("error-settings-shape-title"),
            t!("error-settings-shape-message", path = shown(file)),
        ),
        AgentHookRefusal::UnrecognisedSection { file, section } => AlertWords::new(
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
        } => AlertWords::new(
            t!("error-unknown-hooks-title"),
            t!(
                "error-unknown-hooks-message",
                path = shown(file),
                section = section.as_str(),
                event = event.as_str()
            ),
        ),
        AgentHookRefusal::FileFailed { file, reason } => AlertWords::new(
            t!("error-agent-hooks-unchanged-title"),
            t!(
                "error-agent-hooks-file-failed",
                path = shown(file),
                reason = reason.as_str()
            ),
        ),
        AgentHookRefusal::UnknownAgent(id) => AlertWords::new(
            t!("error-agent-hooks-unchanged-title"),
            t!("error-agent-hooks-unknown-agent", agent = id.as_str()),
        ),
        AgentHookRefusal::NoHelperLink => AlertWords::new(
            t!("error-agent-hooks-unchanged-title"),
            t!("error-agent-hooks-no-home"),
        ),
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
    fn a_change_that_failed_short_of_a_refusal_says_the_hooks_are_unchanged_and_why() {
        let AlertWords { title, message } = failure_alert(&ClientError::Disconnected, home());

        assert_eq!(title, "The hooks were not changed");
        assert_eq!(message, ClientError::Disconnected.to_string());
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
            let message = refusal_alert(refusal, home()).message;
            assert!(
                message.contains("document button beside the agent"),
                "{message}"
            );
        }
        let file_failed = AgentHookRefusal::FileFailed {
            file,
            reason: "Permission denied".to_owned(),
        };
        let message = refusal_alert(&file_failed, home()).message;
        assert!(!message.contains("document button"), "{message}");
    }

    #[test]
    fn a_refused_file_is_named_with_home_as_a_tilde() {
        let refusal = AgentHookRefusal::UnrecognisedEntries {
            file: PathBuf::from("/Users/me/.codex/hooks.json"),
            section: "hooks".to_owned(),
            event: "Stop".to_owned(),
        };
        let AlertWords { title, message } = refusal_alert(&refusal, home());
        assert_eq!(title, t!("error-unknown-hooks-title"));
        assert!(
            message.starts_with("~/.codex/hooks.json holds something under hooks.Stop"),
            "{message}"
        );
    }
}
