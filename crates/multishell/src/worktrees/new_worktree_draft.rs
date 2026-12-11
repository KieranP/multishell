//! What the New Worktree sheet decides: when Create is allowed, what git is
//! asked for, and what a mode switch or a late answer does to the fields.

use std::collections::BTreeSet;

use multishell_core::shared::agents::CUSTOM_ID;
use multishell_daemon::{NewWorktreeBranches, is_valid_branch_name};
use unicode_segmentation::UnicodeSegmentation;

use crate::agent_launch::{FirstTab, agent_display_name};
use crate::words::t;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NewWorktreeDraft {
    /// Typed in new-branch mode, picked in existing-branch mode.
    pub(crate) branch: String,
    pub(crate) creates_branch: bool,
    pub(crate) base_branch: String,
    /// `None` until git has answered for the project.
    branches: Option<NewWorktreeBranches>,
    pub(crate) starts_agent: bool,
    pub(crate) agent_id: String,
    pub(crate) task: String,
    /// The agents the picker lists, installed or typed in settings.
    pub(crate) offered_agent_ids: Vec<String>,
    /// The project's own agent, taken again once the PATH scan offers it.
    preferred_agent_id: Option<String>,
    /// Whether `agent_id` is the user's pick rather than a stand-in.
    is_agent_picked: bool,
    /// What was typed, kept across a visit to the existing-branch picker.
    typed_branch: String,
}

impl NewWorktreeDraft {
    /// The agent rows as the project has them: the switch where it
    /// auto-starts on creation, the picker on its agent.
    pub(crate) fn new(
        starts_agent_by_default: bool,
        preferred_agent_id: Option<String>,
        offered_agent_ids: Vec<String>,
    ) -> NewWorktreeDraft {
        let mut draft = NewWorktreeDraft {
            branch: String::new(),
            creates_branch: true,
            base_branch: String::new(),
            branches: None,
            starts_agent: starts_agent_by_default,
            agent_id: String::new(),
            task: String::new(),
            offered_agent_ids: Vec::new(),
            preferred_agent_id,
            is_agent_picked: false,
            typed_branch: String::new(),
        };
        draft.offer_agents(offered_agent_ids);
        draft
    }

    pub(crate) fn local_branches(&self) -> &[String] {
        self.branches.as_ref().map_or(&[], |it| &it.local)
    }

    pub(crate) fn remote_branches(&self) -> &[String] {
        self.branches.as_ref().map_or(&[], |it| &it.remote)
    }

    pub(crate) fn trimmed_branch(&self) -> &str {
        self.branch.trim()
    }

    /// What git said. `checked_out` is what the existing-branch list must not offer.
    pub(crate) fn finish_loading(
        &mut self,
        read: NewWorktreeBranches,
        checked_out: &BTreeSet<String>,
    ) {
        self.base_branch = read.suggested_base.clone();
        self.branches = Some(read);
        if !self.creates_branch {
            self.fit_picked_branch(checked_out);
        }
    }

    /// Git refuses to check a branch out twice, so those are not offered.
    pub(crate) fn available_branches(&self, checked_out: &BTreeSet<String>) -> Vec<String> {
        self.local_branches()
            .iter()
            .filter(|it| !checked_out.contains(*it))
            .cloned()
            .collect()
    }

    /// The field and the picker share `branch`. Coming back restores what was
    /// typed, never what was picked, which would be a duplicate.
    pub(crate) fn set_creates_branch(&mut self, creates: bool, checked_out: &BTreeSet<String>) {
        if creates == self.creates_branch {
            return;
        }
        self.creates_branch = creates;
        if creates {
            self.branch = std::mem::take(&mut self.typed_branch);
        } else {
            self.typed_branch = std::mem::take(&mut self.branch);
            self.fit_picked_branch(checked_out);
        }
    }

    fn fit_picked_branch(&mut self, checked_out: &BTreeSet<String>) {
        let available = self.available_branches(checked_out);
        if !available.contains(&self.branch) {
            self.branch = available.first().cloned().unwrap_or_default();
        }
    }

    pub(crate) fn shows_no_commits_note(&self) -> bool {
        self.branches.as_ref().is_some_and(|it| !it.has_commits)
    }

    /// The existing-branch picker gives way to a note. Not while loading,
    /// when nothing is known yet.
    pub(crate) fn shows_all_checked_out_note(&self, checked_out: &BTreeSet<String>) -> bool {
        self.branches.is_some() && self.available_branches(checked_out).is_empty()
    }

    /// `qualified` is the typed name with the project's prefix, as git sees it.
    /// An empty field is not yet wrong.
    pub(crate) fn is_branch_name_refused(&self, qualified: &str) -> bool {
        self.creates_branch && !self.trimmed_branch().is_empty() && !is_valid_branch_name(qualified)
    }

    pub(crate) fn can_create(&self, checked_out: &BTreeSet<String>, qualified: &str) -> bool {
        if !self.branches.as_ref().is_some_and(|it| it.has_commits) {
            return false;
        }
        match self.creates_branch {
            true => !self.trimmed_branch().is_empty() && is_valid_branch_name(qualified),
            false => self.available_branches(checked_out).contains(&self.branch),
        }
    }

    /// What the new branch starts from; `None` lets the create pick the
    /// default branch. Never the empty string.
    pub(crate) fn start_point(&self) -> Option<String> {
        (self.creates_branch && !self.base_branch.is_empty()).then(|| self.base_branch.clone())
    }

    pub(crate) fn offers_agents(&self) -> bool {
        !self.offered_agent_ids.is_empty()
    }

    /// The create settings decide while nothing is offered, as before the
    /// PATH scan answers.
    pub(crate) fn first_tab(&self) -> FirstTab {
        if !self.offers_agents() {
            return FirstTab::BySettings;
        }
        if !self.starts_agent || !self.offered_agent_ids.contains(&self.agent_id) {
            return FirstTab::Shell;
        }
        let task = self.task.trim();
        FirstTab::Agent {
            id: self.agent_id.clone(),
            task: (!task.is_empty()).then(|| task.to_owned()),
        }
    }

    /// The PATH scan can land after the sheet opens. A pick the user made
    /// stays while offered; otherwise the project's agent, else the first.
    pub(crate) fn offer_agents(&mut self, offered: Vec<String>) {
        self.offered_agent_ids = offered;
        if self.is_agent_picked && self.offered_agent_ids.contains(&self.agent_id) {
            return;
        }
        self.is_agent_picked = false;
        self.agent_id = self
            .preferred_agent_id
            .clone()
            .filter(|it| self.offered_agent_ids.contains(it))
            .or_else(|| self.offered_agent_ids.first().cloned())
            .unwrap_or_default();
    }

    pub(crate) fn pick_agent(&mut self, id: String) {
        self.agent_id = id;
        self.is_agent_picked = true;
    }

    /// The default button, naming the agent it starts. The custom command's
    /// own name is not a word to put on a button.
    pub(crate) fn create_title(&self) -> String {
        match self.first_tab() {
            FirstTab::Agent { id, .. } if id == CUSTOM_ID => t!("sheet-create-and-start-custom"),
            FirstTab::Agent { id, .. } => {
                t!("sheet-create-and-start", agent = agent_display_name(&id))
            }
            FirstTab::Shell | FirstTab::BySettings => t!("sheet-create-worktree"),
        }
    }
}

/// What the branch field shows of what was typed or pasted: a run of
/// characters unusual in a branch name becomes one `-`. Trailing spaces stay
/// until a word follows. See Docs/design/worktrees/creating-and-removing.md.
pub(crate) fn dashing_unusual_characters(text: &str) -> String {
    let mut result = String::new();
    let mut pending = String::new();
    let mut pending_is_unusual = false;
    let flush = |result: &mut String, pending: &mut String, is_unusual: &mut bool| {
        if !*is_unusual {
            result.push_str(pending);
        } else if !result.is_empty() {
            result.push('-');
        }
        pending.clear();
        *is_unusual = false;
    };
    for character in text.graphemes(true) {
        if character == "-" || !is_usual_in_branch_names(character) {
            pending.push_str(character);
            pending_is_unusual |= character != "-";
        } else {
            flush(&mut result, &mut pending, &mut pending_is_unusual);
            result.push_str(character);
        }
    }
    if !result.is_empty() && pending.chars().all(|it| it == ' ' || it == '\t') {
        return result + &pending;
    }
    flush(&mut result, &mut pending, &mut pending_is_unusual);
    result
}

/// A `/` with a combining mark after it is one character, judged by the slash.
fn is_usual_in_branch_names(character: &str) -> bool {
    character
        .chars()
        .next()
        .is_some_and(|first| first.is_alphanumeric() || "./_".contains(first))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(local: &[&str]) -> NewWorktreeBranches {
        NewWorktreeBranches {
            has_commits: true,
            local: local.iter().map(|it| (*it).to_owned()).collect(),
            remote: vec!["origin/main".to_owned()],
            suggested_base: "main".to_owned(),
        }
    }

    fn checked_out(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|it| (*it).to_owned()).collect()
    }

    #[test]
    fn a_pasted_name_has_each_run_of_unusual_characters_made_one_dash() {
        assert_eq!(
            dashing_unusual_characters("Admin::UsersController#index"),
            "Admin-UsersController-index"
        );
        assert_eq!(dashing_unusual_characters("fix login "), "fix-login ");
        assert_eq!(dashing_unusual_characters("fix  login"), "fix-login");
        assert_eq!(dashing_unusual_characters("#12 tabs"), "12-tabs");
        assert_eq!(dashing_unusual_characters("feat/café-v2"), "feat/café-v2");
        assert_eq!(dashing_unusual_characters("trailing!"), "trailing-");
    }

    #[test]
    fn create_waits_for_gits_answer_and_a_name_it_would_take() {
        let mut draft = NewWorktreeDraft::new(false, None, Vec::new());
        draft.branch = "feat".to_owned();
        assert!(!draft.can_create(&checked_out(&[]), "kp/feat"));

        draft.finish_loading(read(&["main"]), &checked_out(&[]));

        assert!(draft.can_create(&checked_out(&[]), "kp/feat"));
        assert_eq!(draft.start_point().as_deref(), Some("main"));
        draft.branch = "feat..tabs".to_owned();
        assert!(!draft.can_create(&checked_out(&[]), "kp/feat..tabs"));
        assert!(draft.is_branch_name_refused("kp/feat..tabs"));
        draft.branch = "  ".to_owned();
        assert!(!draft.is_branch_name_refused("kp/"));
    }

    #[test]
    fn a_repository_with_no_commits_says_so_and_offers_no_create() {
        let mut draft = NewWorktreeDraft::new(false, None, Vec::new());
        draft.branch = "feat".to_owned();
        draft.finish_loading(
            NewWorktreeBranches {
                has_commits: false,
                ..read(&[])
            },
            &checked_out(&[]),
        );
        assert!(draft.shows_no_commits_note());
        assert!(!draft.can_create(&checked_out(&[]), "feat"));
    }

    #[test]
    fn the_existing_branch_picker_offers_only_branches_not_checked_out_and_keeps_the_typed_name() {
        let held = checked_out(&["main"]);
        let mut draft = NewWorktreeDraft::new(false, None, Vec::new());
        draft.finish_loading(read(&["main", "side", "spike"]), &held);
        draft.branch = "feat/new".to_owned();

        draft.set_creates_branch(false, &held);

        assert_eq!(draft.available_branches(&held), ["side", "spike"]);
        assert_eq!(draft.branch, "side");
        assert_eq!(draft.start_point(), None);
        assert!(draft.can_create(&held, "side"));
        draft.set_creates_branch(true, &held);
        assert_eq!(draft.branch, "feat/new");
    }

    #[test]
    fn every_branch_checked_out_gives_the_picker_a_note_but_not_while_loading() {
        let held = checked_out(&["main"]);
        let mut draft = NewWorktreeDraft::new(false, None, Vec::new());
        draft.set_creates_branch(false, &held);
        assert!(!draft.shows_all_checked_out_note(&held));

        draft.finish_loading(read(&["main"]), &held);

        assert!(draft.shows_all_checked_out_note(&held));
        assert!(!draft.can_create(&held, ""));
    }

    #[test]
    fn the_first_tab_starts_the_picked_agent_with_its_task_or_a_shell_when_switched_off() {
        let offered = vec!["claude".to_owned(), "codex".to_owned()];
        let mut draft = NewWorktreeDraft::new(true, Some("codex".to_owned()), offered);
        assert_eq!(draft.agent_id, "codex");
        draft.task = "  fix the tabs \n".to_owned();
        assert_eq!(
            draft.first_tab(),
            FirstTab::Agent {
                id: "codex".to_owned(),
                task: Some("fix the tabs".to_owned())
            }
        );
        assert_eq!(draft.create_title(), "Create and Start Codex");

        draft.starts_agent = false;

        assert_eq!(draft.first_tab(), FirstTab::Shell);
        assert_eq!(draft.create_title(), "Create Worktree");
        assert_eq!(
            NewWorktreeDraft::new(true, None, Vec::new()).first_tab(),
            FirstTab::BySettings
        );
    }

    #[test]
    fn a_picked_agent_outlasts_a_late_scan_that_still_offers_it() {
        let mut draft = NewWorktreeDraft::new(true, Some("codex".to_owned()), Vec::new());
        draft.offer_agents(vec!["claude".to_owned()]);
        assert_eq!(draft.agent_id, "claude");
        draft.offer_agents(vec!["claude".to_owned(), "codex".to_owned()]);
        assert_eq!(draft.agent_id, "codex");

        draft.pick_agent("claude".to_owned());
        draft.offer_agents(vec!["codex".to_owned(), "claude".to_owned()]);

        assert_eq!(draft.agent_id, "claude");
    }
}
