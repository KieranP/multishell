//! What the New Worktree sheet decides: when Create is allowed, what git is asked for, and what a
//! project or mode switch or a late answer does to the fields.

use std::collections::BTreeSet;
use std::path::Path;

use multishell_core::integrations::agents::CUSTOM_ID;
use multishell_core::model::project::ProjectId;
use multishell_core::trimming::{trimmed_of_all_whitespace, trimmed_of_all_whitespace_or_none};
use multishell_git::{NewWorktreeBranches, is_valid_branch_name};
use unicode_segmentation::UnicodeSegmentation;

use super::creation::BranchChoice;
use crate::abbreviated_path::abbreviated_path;
use crate::agent_launch::{FirstTab, agent_display_name};
use crate::dialogs::ask_failure::AskFailure;
use crate::words::t;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NewWorktreeDraft {
    /// `None` leaves the picker blank, as after the project is removed.
    project: Option<ProjectId>,
    /// Typed in new-branch mode, picked in existing-branch mode.
    pub(super) branch: String,
    pub(super) creates_branch: bool,
    pub(super) base_branch: String,
    /// Git's answer, `None` until it comes for the project picked.
    branches: Option<NewWorktreeBranches>,
    /// Why git's answer for the project picked never came.
    branches_unread: Option<AskFailure>,
    pub(super) starts_agent: bool,
    pub(super) agent_id: String,
    pub(super) task: String,
    /// The agents the picker lists, installed or typed in settings.
    pub(super) offered_agent_ids: Vec<String>,
    /// The project's own agent, taken again once the PATH scan offers it.
    preferred_agent_id: Option<String>,
    /// Whether `agent_id` is the user's pick rather than a stand-in.
    is_agent_picked: bool,
    /// What was typed, kept across a visit to the existing-branch picker.
    typed_branch: String,
}

impl NewWorktreeDraft {
    /// Nothing is known of `project` until git answers; the agent rows wait
    /// for `fit_agent`.
    pub(super) fn new(project: Option<ProjectId>) -> NewWorktreeDraft {
        NewWorktreeDraft {
            project,
            branch: String::new(),
            creates_branch: true,
            base_branch: String::new(),
            branches: None,
            branches_unread: None,
            starts_agent: false,
            agent_id: String::new(),
            task: String::new(),
            offered_agent_ids: Vec::new(),
            preferred_agent_id: None,
            is_agent_picked: false,
            typed_branch: String::new(),
        }
    }

    pub(super) fn project(&self) -> Option<&ProjectId> {
        self.project.as_ref()
    }

    /// Forgets what git said of the project left; the typed name is the
    /// user's and stays. `false` where `project` was already the one.
    pub(super) fn pick_project(&mut self, project: ProjectId) -> bool {
        if self.project.as_ref() == Some(&project) {
            return false;
        }
        self.project = Some(project);
        self.forget_branches();
        true
    }

    /// A project removed while the sheet is up leaves the picker blank rather
    /// than on a choice the list no longer has.
    pub(super) fn forget_project_unless_in<'a>(
        &mut self,
        mut listed: impl Iterator<Item = &'a ProjectId>,
    ) {
        if let Some(project) = &self.project
            && !listed.any(|it| it == project)
        {
            self.project = None;
            self.forget_branches();
        }
    }

    fn forget_branches(&mut self) {
        self.branches = None;
        self.branches_unread = None;
        self.base_branch.clear();
    }

    pub(super) fn local_branches(&self) -> &[String] {
        self.branches.as_ref().map_or(&[], |it| &it.local)
    }

    pub(super) fn remote_branches(&self) -> &[String] {
        self.branches.as_ref().map_or(&[], |it| &it.remote)
    }

    pub(super) fn trimmed_branch(&self) -> &str {
        trimmed_of_all_whitespace(&self.branch)
    }

    /// What git said of `project`, dropped once the picker has moved on.
    /// `checked_out` is what the existing-branch list must not offer.
    pub(super) fn finish_loading(
        &mut self,
        project: &ProjectId,
        read: NewWorktreeBranches,
        checked_out: &BTreeSet<String>,
    ) {
        if self.project.as_ref() != Some(project) {
            return;
        }
        self.base_branch = read.suggested_base.clone();
        self.branches_unread = None;
        self.branches = Some(read);
        if !self.creates_branch {
            self.fit_picked_branch(checked_out);
        }
    }

    /// Dropped as an answer is once the picker has moved on.
    pub(super) fn fail_loading(&mut self, project: &ProjectId, failure: AskFailure) {
        if self.project.as_ref() == Some(project) {
            self.branches_unread = Some(failure);
        }
    }

    pub(super) fn branches_unread(&self) -> Option<&AskFailure> {
        self.branches_unread.as_ref()
    }

    /// Git refuses to check a branch out twice, so those are not offered.
    pub(super) fn available_branches(&self, checked_out: &BTreeSet<String>) -> Vec<String> {
        self.local_branches()
            .iter()
            .filter(|it| !checked_out.contains(*it))
            .cloned()
            .collect()
    }

    /// The field and the picker share `branch`. Coming back restores what was
    /// typed, never what was picked, which would be a duplicate.
    pub(super) fn set_creates_branch(&mut self, creates: bool, checked_out: &BTreeSet<String>) {
        if creates == self.creates_branch {
            return;
        }
        self.creates_branch = creates;
        if creates {
            self.branch = std::mem::take(&mut self.typed_branch);
        } else {
            self.typed_branch = self.branch.clone();
            self.fit_picked_branch(checked_out);
        }
    }

    fn fit_picked_branch(&mut self, checked_out: &BTreeSet<String>) {
        let available = self.available_branches(checked_out);
        if !available.contains(&self.branch) {
            self.branch = available.first().cloned().unwrap_or_default();
        }
    }

    pub(super) fn shows_no_commits_note(&self) -> bool {
        self.branches.as_ref().is_some_and(|it| !it.has_commits)
    }

    /// The existing-branch picker gives way to a note. Not while loading,
    /// when nothing is known yet.
    pub(super) fn shows_all_checked_out_note(&self, checked_out: &BTreeSet<String>) -> bool {
        self.branches.as_ref().is_some() && self.available_branches(checked_out).is_empty()
    }

    /// `qualified` is the typed name with the project's prefix, as git sees it.
    /// An empty field is not yet wrong.
    pub(super) fn is_branch_name_refused(&self, qualified: &str) -> bool {
        self.creates_branch && !self.trimmed_branch().is_empty() && !is_valid_branch_name(qualified)
    }

    pub(super) fn can_create(&self, checked_out: &BTreeSet<String>, qualified: &str) -> bool {
        if !self.branches.as_ref().is_some_and(|it| it.has_commits) {
            return false;
        }
        match self.creates_branch {
            true => !self.trimmed_branch().is_empty() && is_valid_branch_name(qualified),
            false => self.available_branches(checked_out).contains(&self.branch),
        }
    }

    /// A start point is never the empty string: with none the create picks the default branch.
    pub(super) fn branch_choice(&self) -> BranchChoice {
        if !self.creates_branch {
            return BranchChoice::Existing(self.branch.clone());
        }
        BranchChoice::New {
            typed: self.branch.clone(),
            start_point: (!self.base_branch.is_empty()).then(|| self.base_branch.clone()),
        }
    }

    pub(super) fn offers_agents(&self) -> bool {
        !self.offered_agent_ids.is_empty()
    }

    /// The create settings decide while nothing is offered, as before the
    /// PATH scan answers.
    pub(super) fn first_tab(&self) -> FirstTab {
        if !self.offers_agents() {
            return FirstTab::BySettings;
        }
        if !self.starts_agent || !self.offered_agent_ids.contains(&self.agent_id) {
            return FirstTab::Shell;
        }
        FirstTab::Agent {
            id: self.agent_id.clone(),
            task: trimmed_of_all_whitespace_or_none(&self.task).map(str::to_owned),
        }
    }

    /// The agent rows as a newly picked project has them: the switch where it
    /// auto-starts on creation, the picker on its agent. The task stays.
    pub(super) fn fit_agent(
        &mut self,
        starts_by_default: bool,
        preferred: Option<String>,
        offered: Vec<String>,
    ) {
        self.starts_agent = starts_by_default;
        self.preferred_agent_id = preferred;
        self.is_agent_picked = false;
        self.offer_agents(offered);
    }

    /// The PATH scan can land after the sheet opens. A pick the user made
    /// stays while offered; otherwise the project's agent, else the first.
    pub(super) fn offer_agents(&mut self, offered: Vec<String>) {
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

    pub(super) fn pick_agent(&mut self, id: String) {
        self.agent_id = id;
        self.is_agent_picked = true;
    }

    /// The default button, naming the agent it starts. The custom command's
    /// own name is not a word to put on a button.
    pub(super) fn create_title(&self) -> String {
        match self.first_tab() {
            FirstTab::Agent { id, .. } if id == CUSTOM_ID => t!("sheet-create-and-start-custom"),
            FirstTab::Agent { id, .. } => {
                t!("sheet-create-and-start", agent = agent_display_name(&id))
            }
            FirstTab::Shell | FirstTab::BySettings => t!("sheet-create-worktree"),
        }
    }
}

/// What the Location row shows: a dash while there is no project or no name
/// to place, else the folder with `home` as `~`.
pub(super) fn planned_location(name: &str, folder: Option<&Path>, home: Option<&Path>) -> String {
    match folder {
        Some(folder) if !name.trim().is_empty() => abbreviated_path(folder, home),
        _ => "\u{2014}".to_owned(),
    }
}

/// The branch field's text: each run of characters unusual in a branch name is
/// one `-`. See docs/design/worktrees/creating.md.
pub(super) fn dashing_unusual_characters(text: &str) -> String {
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
    if !result.is_empty() && trimmed_of_all_whitespace(&pending).is_empty() {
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
            is_list_read: true,
            local: local.iter().map(|it| (*it).to_owned()).collect(),
            remote: vec!["origin/main".to_owned()],
            suggested_base: "main".to_owned(),
            default_branch: Some("origin/main".to_owned()),
        }
    }

    fn checked_out(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|it| (*it).to_owned()).collect()
    }

    fn widgets() -> ProjectId {
        ProjectId::new("/code/widgets")
    }

    fn loaded(local: &[&str], held: &BTreeSet<String>) -> NewWorktreeDraft {
        let mut draft = NewWorktreeDraft::new(Some(widgets()));
        draft.finish_loading(&widgets(), read(local), held);
        draft
    }

    fn with_agents(starts: bool, preferred: Option<&str>, offered: &[&str]) -> NewWorktreeDraft {
        let mut draft = NewWorktreeDraft::new(Some(widgets()));
        let offered = offered.iter().map(|it| (*it).to_owned()).collect();
        draft.fit_agent(starts, preferred.map(str::to_owned), offered);
        draft
    }

    #[test]
    fn a_failed_read_is_said_of_the_project_picked_until_it_is_read_or_left() {
        let gadgets = ProjectId::new("/code/gadgets");
        let mut draft = NewWorktreeDraft::new(Some(widgets()));

        draft.fail_loading(&gadgets, AskFailure::HostAway);
        assert_eq!(draft.branches_unread(), None);
        draft.fail_loading(&widgets(), AskFailure::HostAway);
        assert_eq!(draft.branches_unread(), Some(&AskFailure::HostAway));

        draft.finish_loading(&widgets(), read(&["main"]), &BTreeSet::new());
        assert_eq!(draft.branches_unread(), None);
        draft.fail_loading(&widgets(), AskFailure::HostAway);
        draft.pick_project(gadgets);
        assert_eq!(draft.branches_unread(), None);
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
    fn a_slash_before_a_combining_mark_is_kept_with_its_mark() {
        let name = "feat/\u{301}x";
        assert_eq!(dashing_unusual_characters(name), name);
    }

    #[test]
    fn any_space_ending_a_pasted_name_waits_for_a_word_and_is_trimmed() {
        for space in ["\u{a0}", "\u{3000}", " \u{202f}", "\u{200b}", "\n"] {
            let mut draft = NewWorktreeDraft::new(Some(widgets()));
            draft.branch = dashing_unusual_characters(&format!("fix-login{space}"));
            assert_eq!(draft.trimmed_branch(), "fix-login");
            let word_after = dashing_unusual_characters(&format!("{}page", draft.branch));
            assert_eq!(word_after, "fix-login-page");
        }
    }

    fn new_branch(typed: &str, start_point: Option<&str>) -> BranchChoice {
        BranchChoice::New {
            typed: typed.to_owned(),
            start_point: start_point.map(str::to_owned),
        }
    }

    #[test]
    fn create_waits_for_gits_answer_and_a_name_it_would_take() {
        let mut draft = NewWorktreeDraft::new(Some(widgets()));
        draft.branch = "feat".to_owned();
        assert!(!draft.can_create(&checked_out(&[]), "kp/feat"));

        draft.finish_loading(&widgets(), read(&["main"]), &checked_out(&[]));

        assert!(draft.can_create(&checked_out(&[]), "kp/feat"));
        assert_eq!(draft.branch_choice(), new_branch("feat", Some("main")));
        draft.branch = "feat..tabs".to_owned();
        assert!(!draft.can_create(&checked_out(&[]), "kp/feat..tabs"));
        assert!(draft.is_branch_name_refused("kp/feat..tabs"));
        draft.branch = "  ".to_owned();
        assert!(!draft.is_branch_name_refused("kp/"));
    }

    #[test]
    fn a_repository_with_no_commits_says_so_and_offers_no_create() {
        let mut draft = NewWorktreeDraft::new(Some(widgets()));
        draft.branch = "feat".to_owned();
        draft.finish_loading(
            &widgets(),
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
        let mut draft = loaded(&["main", "side", "spike"], &held);
        draft.branch = "feat/new".to_owned();

        draft.set_creates_branch(false, &held);

        assert_eq!(draft.available_branches(&held), ["side", "spike"]);
        assert_eq!(
            draft.branch_choice(),
            BranchChoice::Existing("side".to_owned())
        );
        assert!(draft.can_create(&held, "side"));
        draft.set_creates_branch(true, &held);
        assert_eq!(draft.branch, "feat/new");
    }

    #[test]
    fn a_typed_name_that_is_an_existing_branch_is_the_one_the_picker_shows() {
        let held = checked_out(&["main"]);
        let mut draft = loaded(&["main", "side", "spike"], &held);
        draft.branch = "spike".to_owned();

        draft.set_creates_branch(false, &held);
        assert_eq!(draft.branch, "spike");

        draft.set_creates_branch(true, &held);
        assert_eq!(draft.branch, "spike");
    }

    #[test]
    fn every_branch_checked_out_gives_the_picker_a_note_but_not_while_loading() {
        let held = checked_out(&["main"]);
        let mut draft = NewWorktreeDraft::new(Some(widgets()));
        draft.set_creates_branch(false, &held);
        assert!(!draft.shows_all_checked_out_note(&held));

        draft.finish_loading(&widgets(), read(&["main"]), &held);

        assert!(draft.shows_all_checked_out_note(&held));
        assert!(!draft.can_create(&held, ""));
    }

    #[test]
    fn the_first_tab_starts_the_picked_agent_with_its_task_or_a_shell_when_switched_off() {
        let mut draft = with_agents(true, Some("codex"), &["claude", "codex"]);
        assert_eq!(draft.agent_id, "codex");
        draft.task = "\u{200b}  fix the tabs \n\u{200b}".to_owned();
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
            with_agents(true, None, &[]).first_tab(),
            FirstTab::BySettings
        );
    }

    #[test]
    fn a_picked_agent_outlasts_a_late_scan_that_still_offers_it() {
        let mut draft = with_agents(true, Some("codex"), &[]);
        draft.offer_agents(vec!["claude".to_owned()]);
        assert_eq!(draft.agent_id, "claude");
        draft.offer_agents(vec!["claude".to_owned(), "codex".to_owned()]);
        assert_eq!(draft.agent_id, "codex");

        draft.pick_agent("claude".to_owned());
        draft.offer_agents(vec!["codex".to_owned(), "claude".to_owned()]);

        assert_eq!(draft.agent_id, "claude");
    }

    #[test]
    fn a_late_answer_for_a_project_the_picker_has_left_cannot_enable_create() {
        let gadgets = ProjectId::new("/code/gadgets");
        let mut draft = NewWorktreeDraft::new(Some(widgets()));
        draft.branch = "feat".to_owned();

        assert!(draft.pick_project(gadgets.clone()));
        draft.finish_loading(&widgets(), read(&["main"]), &checked_out(&[]));

        assert!(!draft.can_create(&checked_out(&[]), "feat"));
        assert_eq!(draft.branch_choice(), new_branch("feat", None));
        draft.finish_loading(&gadgets, read(&["trunk"]), &checked_out(&[]));
        assert!(draft.can_create(&checked_out(&[]), "feat"));
        assert_eq!(draft.local_branches(), ["trunk"]);
    }

    #[test]
    fn picking_another_project_forgets_its_branches_but_keeps_the_typed_name() {
        let mut draft = loaded(&["main"], &checked_out(&[]));
        draft.branch = "feat".to_owned();

        assert!(draft.pick_project(ProjectId::new("/code/gadgets")));

        assert_eq!(draft.branch, "feat");
        assert!(draft.local_branches().is_empty());
        assert!(draft.base_branch.is_empty());
        assert!(!draft.pick_project(ProjectId::new("/code/gadgets")));
    }

    #[test]
    fn a_project_removed_while_the_sheet_is_up_blanks_the_picker_and_create() {
        let mut draft = loaded(&["main"], &checked_out(&[]));
        draft.branch = "feat".to_owned();
        let gadgets = ProjectId::new("/code/gadgets");

        draft.forget_project_unless_in([widgets()].iter());
        assert_eq!(draft.project(), Some(&widgets()));
        draft.forget_project_unless_in([gadgets].iter());

        assert_eq!(draft.project(), None);
        assert!(!draft.can_create(&checked_out(&[]), "feat"));
        assert!(!draft.shows_no_commits_note());
    }

    #[test]
    fn a_newly_picked_projects_agent_rows_follow_its_settings_but_keep_the_task() {
        let mut draft = with_agents(true, Some("codex"), &["claude", "codex"]);
        draft.pick_agent("claude".to_owned());
        draft.task = "fix the tabs".to_owned();

        draft.fit_agent(false, None, vec!["claude".to_owned(), "codex".to_owned()]);

        assert!(!draft.starts_agent);
        assert_eq!(draft.agent_id, "claude");
        assert_eq!(draft.task, "fix the tabs");
        draft.fit_agent(
            true,
            Some("codex".to_owned()),
            draft.offered_agent_ids.clone(),
        );
        assert_eq!(draft.agent_id, "codex");
    }

    #[test]
    fn the_location_is_a_dash_until_there_is_a_project_and_a_name() {
        let folder = Path::new("/Users/me/code/widgets-worktrees/feat");
        let home = Some(Path::new("/Users/me"));

        assert_eq!(planned_location("  ", Some(folder), home), "\u{2014}");
        assert_eq!(planned_location("feat", None, home), "\u{2014}");
        assert_eq!(
            planned_location("feat", Some(folder), home),
            "~/code/widgets-worktrees/feat"
        );
    }
}
