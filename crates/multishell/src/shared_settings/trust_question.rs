//! What the trust question says: the lines of the file a yes would cover, in
//! Swift's words and order.

use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::{
    SharedProjectSettings, TrustCovered, TrustCoveredField, TrustCoveredStart,
};

use crate::words::t;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TrustQuestion {
    pub(super) project: ProjectId,
    pub(super) project_name: String,
    /// The lines of the file the answer covers, not the whole file.
    pub(super) covered_text: String,
    /// The sha256 of the file they came from, which the answer is stored against.
    pub(super) digest: String,
}

impl TrustQuestion {
    pub(super) fn about(project: &Project, shared: &SharedProjectSettings) -> Option<Self> {
        if !project.settings.needs_trust_decision(shared) {
            return None;
        }
        Some(TrustQuestion {
            project: project.id().clone(),
            project_name: project.name(),
            covered_text: covered_text(&shared.trust_covered()),
            digest: shared.digest()?.to_owned(),
        })
    }

    pub(crate) fn project(&self) -> &ProjectId {
        &self.project
    }

    #[cfg(test)]
    pub(crate) fn is_about_for_test(&self, covered_text: &str, digest: &str) -> bool {
        self.covered_text == covered_text && self.digest == digest
    }
}

fn covered_text(covered: &TrustCovered) -> String {
    let mut blocks: Vec<String> = covered
        .fields
        .iter()
        .map(|(field, value)| format!("{}:\n{value}", field_name(*field)))
        .collect();
    if !covered.starts.is_empty() {
        let starts: Vec<String> = covered.starts.iter().map(|it| start_name(*it)).collect();
        blocks.push(starts.join("\n"));
    }
    if !covered.actions.is_empty() {
        let actions: Vec<String> = covered
            .actions
            .iter()
            .map(|action| format!("{}: {}", action.name, action.command))
            .collect();
        blocks.push(format!(
            "{}:\n{}",
            t!("shared-settings-actions"),
            actions.join("\n")
        ));
    }
    with_hidden_characters_spelled_out(&blocks.join("\n\n"))
}

/// A bidirectional override or a zero-width space makes a command read as
/// another one.
pub(crate) fn with_hidden_characters_spelled_out(text: &str) -> String {
    text.chars()
        .map(|character| match is_hidden(character) {
            true => character.escape_unicode().to_string(),
            false => character.to_string(),
        })
        .collect()
}

/// The zero-width joiner is let through, as emoji are made with it.
fn is_hidden(character: char) -> bool {
    let is_invisible_format = matches!(
        character,
        '\u{ad}'
            | '\u{61c}'
            | '\u{200b}'
            | '\u{200c}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
            | '\u{e0000}'..='\u{e007f}'
    );
    is_invisible_format || (character.is_control() && !matches!(character, '\n' | '\t'))
}

fn field_name(field: TrustCoveredField) -> String {
    match field {
        TrustCoveredField::WorktreeDirectory => t!("shared-settings-worktree-directory"),
        TrustCoveredField::PreCreateHook => t!("shared-settings-pre-create"),
        TrustCoveredField::PostCreateHook => t!("shared-settings-post-create"),
        TrustCoveredField::PreDeleteHook => t!("shared-settings-pre-delete"),
        TrustCoveredField::PostDeleteHook => t!("shared-settings-post-delete"),
        TrustCoveredField::LinkedPaths => t!("shared-settings-linked"),
        TrustCoveredField::CopiedPaths => t!("shared-settings-copied"),
    }
}

fn start_name(start: TrustCoveredStart) -> String {
    match start {
        TrustCoveredStart::StartsAgent => t!("shared-settings-starts-agent"),
        TrustCoveredStart::StartsAgentOnCreate => t!("shared-settings-starts-agent-on-create"),
        TrustCoveredStart::OpensTerminal => t!("shared-settings-opens-terminal"),
        TrustCoveredStart::OpensTerminalOnCreate => {
            t!("shared-settings-opens-terminal-on-create")
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn text_for(json: &str) -> Option<String> {
        let shared = SharedProjectSettings::from_file_bytes(json.as_bytes()).unwrap();
        TrustQuestion::about(&Project::new(Path::new("/repos/acme")), &shared)
            .map(|it| it.covered_text)
    }

    #[test]
    fn the_question_lists_each_thing_asked_for_under_its_name_with_its_value_whole() {
        let text = text_for(
            r#"{ "worktreeDirectory": ".trees", "preCreateHook": "a", "postCreateHook": "npm ci\nmake",
                 "preDeleteHook": "c", "postDeleteHook": "d", "linkedPaths": "node_modules",
                 "copiedPaths": ".env", "autoStartAgent": true, "autoStartAgentOnCreate": true,
                 "opensTerminalOnSelect": true, "opensTerminalOnCreate": true,
                 "branchPrefix": "team/",
                 "actions": [{ "name": "Serve", "command": "bin/dev" },
                             { "name": "Migrate", "command": "rake db" }] }"#,
        );

        assert_eq!(
            text.as_deref(),
            Some(
                "worktree directory:\n.trees\n\n\
                 pre-create:\na\n\n\
                 post-create:\nnpm ci\nmake\n\n\
                 pre-delete:\nc\n\n\
                 post-delete:\nd\n\n\
                 linked:\nnode_modules\n\n\
                 copied:\n.env\n\n\
                 start the agent in a worktree's first tab\n\
                 start the agent in each new worktree\n\
                 open a terminal when a worktree is turned to\n\
                 open a terminal in each new worktree\n\n\
                 actions:\nServe: bin/dev\nMigrate: rake db"
            )
        );
    }

    #[test]
    fn a_file_that_asks_for_nothing_raises_no_question() {
        assert_eq!(text_for(r#"{ "branchPrefix": "team/" }"#), None);
    }

    #[test]
    fn characters_that_hide_or_reorder_a_command_are_spelled_out() {
        let text = text_for(r#"{ "postCreateHook": "npm\u202e ci\u200b\r\n\tmake 👩‍💻 é" }"#);

        assert_eq!(
            text.as_deref(),
            Some("post-create:\nnpm\\u{202e} ci\\u{200b}\\u{d}\n\tmake 👩‍💻 é")
        );
    }
}
