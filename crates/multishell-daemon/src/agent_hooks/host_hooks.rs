//! Each agent's hooks on this host as Settings lists and changes them: where
//! the file is, whether ours are in it, and why a change was refused.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use multishell_core::shared::system_words::system_words;
use serde::{Deserialize, Serialize};

use super::catalogue::{integration, integrations};
use super::installation::InstallState;

/// One agent's file, read in the host's login shell's environment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentHookFile {
    pub agent: String,
    #[serde(with = "multishell_core::shared::wire_path")]
    pub file: PathBuf,
    pub state: InstallState,
    /// What an install writes, for Settings to show and copy. Made here, as
    /// it names this host's helper link.
    pub snippet: String,
}

/// Add and Update both install: the write replaces whatever of ours is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentHookChange {
    Install,
    Remove,
}

/// Why a host left an agent's file as it was. The app words each, and the helper prints these.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum AgentHookRefusal {
    #[error("no hooks for {0}")]
    UnknownAgent(String),
    #[error("no home folder to find the helper's link in")]
    NoHelperLink,
    #[error("{} is not plain JSON, so Multishell will not rewrite it.", .file.display())]
    NotPlainJson {
        #[serde(with = "multishell_core::shared::wire_path")]
        file: PathBuf,
    },
    #[error("{} is not a JSON object, so Multishell will not rewrite it.", .file.display())]
    NotAnObject {
        #[serde(with = "multishell_core::shared::wire_path")]
        file: PathBuf,
    },
    #[error(
        "{} holds something under {section} that Multishell does not recognise.",
        .file.display()
    )]
    UnrecognisedSection {
        #[serde(with = "multishell_core::shared::wire_path")]
        file: PathBuf,
        section: String,
    },
    #[error(
        "{} holds something under {section}.{event} that Multishell does not recognise.",
        .file.display()
    )]
    UnrecognisedEntries {
        #[serde(with = "multishell_core::shared::wire_path")]
        file: PathBuf,
        section: String,
        event: String,
    },
    /// The system's own words for a read or write that failed.
    #[error("{}: {reason}", .file.display())]
    FileFailed {
        #[serde(with = "multishell_core::shared::wire_path")]
        file: PathBuf,
        reason: String,
    },
}

impl AgentHookRefusal {
    pub(super) fn file_failed(file: &Path, error: &io::Error) -> AgentHookRefusal {
        AgentHookRefusal::FileFailed {
            file: file.to_path_buf(),
            reason: system_words(error),
        }
    }
}

/// Every agent's file in catalogue order, `helper` being what a current
/// hook line runs.
pub(crate) fn hook_files(
    environment: &HashMap<String, String>,
    helper: &str,
) -> Vec<AgentHookFile> {
    integrations()
        .map(|integration| {
            let file = integration.file(environment);
            let state = integration.install_state(&file, helper);
            AgentHookFile {
                agent: integration.id.to_owned(),
                file,
                state,
                snippet: integration.snippet(helper),
            }
        })
        .collect()
}

pub(crate) fn change_hooks(
    agent: &str,
    change: AgentHookChange,
    environment: &HashMap<String, String>,
    helper: &str,
) -> Result<(), AgentHookRefusal> {
    let integration =
        integration(agent).ok_or_else(|| AgentHookRefusal::UnknownAgent(agent.to_owned()))?;
    let file = integration.file(environment);
    match change {
        AgentHookChange::Install => integration.install(&file, helper),
        AgentHookChange::Remove => integration.remove(&file),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    const HELPER: &str = "$HOME/bin/multishell";

    fn home(path: &Path) -> HashMap<String, String> {
        HashMap::from([("HOME".to_owned(), path.display().to_string())])
    }

    fn state_of(agent: &str, files: &[AgentHookFile]) -> Option<InstallState> {
        files
            .iter()
            .find(|file| file.agent == agent)
            .map(|file| file.state)
    }

    #[test]
    fn every_agent_is_listed_in_catalogue_order_with_its_file_under_the_home() {
        let scratch = scratch_dir("host-hooks");
        let files = hook_files(&home(scratch.path()), HELPER);
        let agents: Vec<&str> = files.iter().map(|file| file.agent.as_str()).collect();
        assert_eq!(
            agents,
            [
                "claude",
                "codex",
                "gemini",
                "antigravity",
                "copilot",
                "opencode"
            ]
        );
        assert_eq!(files[0].file, scratch.path().join(".claude/settings.json"));
        assert!(files.iter().all(|file| file.state == InstallState::Absent));
    }

    #[test]
    fn an_install_then_a_remove_moves_the_agents_file_from_absent_to_current_and_back() {
        let scratch = scratch_dir("host-hooks");
        let environment = home(scratch.path());
        change_hooks("codex", AgentHookChange::Install, &environment, HELPER).unwrap();
        let files = hook_files(&environment, HELPER);
        assert_eq!(state_of("codex", &files), Some(InstallState::Current));
        assert_eq!(state_of("claude", &files), Some(InstallState::Absent));

        change_hooks("codex", AgentHookChange::Remove, &environment, HELPER).unwrap();
        let files = hook_files(&environment, HELPER);
        assert_eq!(state_of("codex", &files), Some(InstallState::Absent));
    }

    #[test]
    fn each_file_carries_what_an_install_writes_for_settings_to_show() {
        let scratch = scratch_dir("host-hooks");
        let environment = home(scratch.path());
        change_hooks("copilot", AgentHookChange::Install, &environment, HELPER).unwrap();
        let files = hook_files(&environment, HELPER);
        let Some(copilot) = files.iter().find(|file| file.agent == "copilot") else {
            panic!("no copilot in {files:?}");
        };
        assert_eq!(fs::read_to_string(&copilot.file).unwrap(), copilot.snippet);
        let Some(opencode) = files.iter().find(|file| file.agent == "opencode") else {
            panic!("no opencode in {files:?}");
        };
        assert!(
            opencode.snippet.contains("homedir() + \"/bin/multishell\""),
            "{}",
            opencode.snippet
        );
    }

    #[test]
    fn hooks_another_helper_path_wrote_read_as_stale() {
        let scratch = scratch_dir("host-hooks");
        let environment = home(scratch.path());
        change_hooks(
            "copilot",
            AgentHookChange::Install,
            &environment,
            "/old/multishell",
        )
        .unwrap();
        let files = hook_files(&environment, HELPER);
        assert_eq!(state_of("copilot", &files), Some(InstallState::Stale));
    }

    #[test]
    fn a_settings_file_with_a_comment_is_refused_naming_the_file() {
        let scratch = scratch_dir("host-hooks");
        let file = scratch.path().join(".claude/settings.json");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "{ // mine\n}").unwrap();
        let refusal = change_hooks(
            "claude",
            AgentHookChange::Install,
            &home(scratch.path()),
            HELPER,
        );
        assert_eq!(
            refusal,
            Err(AgentHookRefusal::NotPlainJson { file: file.clone() })
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), "{ // mine\n}");
    }

    #[test]
    fn an_unwritable_folder_is_refused_with_the_file_it_was_writing() {
        let scratch = scratch_dir("host-hooks");
        fs::write(scratch.path().join(".copilot"), "a file, not a folder").unwrap();
        let refusal = change_hooks(
            "copilot",
            AgentHookChange::Install,
            &home(scratch.path()),
            HELPER,
        );
        let Err(AgentHookRefusal::FileFailed { file, .. }) = refusal else {
            panic!("{refusal:?}");
        };
        assert_eq!(file, scratch.path().join(".copilot/hooks/multishell.json"));
    }

    #[test]
    fn an_agent_with_no_hooks_is_refused_by_its_id() {
        let refusal = change_hooks("nonesuch", AgentHookChange::Remove, &HashMap::new(), HELPER);
        assert_eq!(
            refusal,
            Err(AgentHookRefusal::UnknownAgent("nonesuch".to_owned()))
        );
    }

    #[test]
    fn a_refusal_crosses_the_wire_unchanged() {
        let refusal = AgentHookRefusal::UnrecognisedEntries {
            file: PathBuf::from("/home/me/.codex/hooks.json"),
            section: "hooks".to_owned(),
            event: "Stop".to_owned(),
        };
        let wire = serde_json::to_string(&refusal).unwrap();
        assert_eq!(
            serde_json::from_str::<AgentHookRefusal>(&wire).unwrap(),
            refusal
        );
    }

    #[test]
    fn a_refusal_says_what_it_would_not_rewrite_in_the_helpers_words() {
        let file = PathBuf::from("/h/.claude/settings.json");
        assert_eq!(
            AgentHookRefusal::NotPlainJson { file: file.clone() }.to_string(),
            "/h/.claude/settings.json is not plain JSON, so Multishell will not rewrite it."
        );
        assert_eq!(
            AgentHookRefusal::UnrecognisedEntries {
                file,
                section: "hooks".to_owned(),
                event: "Stop".to_owned()
            }
            .to_string(),
            "/h/.claude/settings.json holds something under hooks.Stop that Multishell does not recognise."
        );
    }
}
