//! The projects and rows the sidebar lists, narrowed by the filter; a project whose name matches
//! keeps every row. See docs/design/worktrees/sidebar.md.

use std::collections::BTreeSet;

use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::shared::text::folded_contains;
use multishell_core::trimming::trimmed_of_all_whitespace;

use crate::words::t;

pub(super) struct ListingEntry<'a> {
    pub(super) project: &'a Project,
    pub(super) worktrees: Vec<&'a Worktree>,
    /// Those the user hid, in a section of their own under the rest; the
    /// filter narrows them as it does the others.
    pub(super) hidden: Vec<&'a Worktree>,
    /// While the filter has text it holds every project open, bar those
    /// collapsed under it.
    pub(super) is_expanded: bool,
    /// Collapsed until clicked, and the filter leaves it so.
    pub(super) is_hidden_section_expanded: bool,
}

impl<'a> ListingEntry<'a> {
    pub(super) fn shows_hidden_section_row(&self) -> bool {
        self.is_expanded && !self.hidden.is_empty()
    }

    pub(super) fn shows_hidden_worktrees(&self) -> bool {
        self.shows_hidden_section_row() && self.is_hidden_section_expanded
    }

    /// Those with a row drawn, the Hidden section's where it is open, in listing order.
    pub(super) fn shown_worktrees(&self) -> impl Iterator<Item = &'a Worktree> {
        let shown = self.is_expanded.then_some(&self.worktrees);
        let hidden = self.shows_hidden_worktrees().then_some(&self.hidden);
        shown.into_iter().chain(hidden).flatten().copied()
    }
}

/// What the sidebar keeps for the listing besides the saved workspace.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ListingState {
    pub(super) filter_text: String,
    /// Projects whose chevron was clicked while the filter had text.
    pub(super) collapsed_while_filtering: BTreeSet<ProjectId>,
    pub(super) expanded_hidden_sections: BTreeSet<ProjectId>,
}

impl ListingState {
    /// The text the rows are matched against, so two that differ only in the
    /// spaces around them find the same rows.
    pub(crate) fn matched_text(&self) -> &str {
        trimmed_of_all_whitespace(&self.filter_text)
    }

    pub(super) fn is_filtering(&self) -> bool {
        !self.matched_text().is_empty()
    }

    /// The chevron: while filtering it collapses the project for that text
    /// alone; otherwise the caller sets the stored flag.
    pub(crate) fn toggle_while_filtering(&mut self, project: &ProjectId) {
        if !self.collapsed_while_filtering.remove(project) {
            self.collapsed_while_filtering.insert(project.clone());
        }
    }

    pub(crate) fn toggle_hidden_section(&mut self, project: &ProjectId) {
        if !self.expanded_hidden_sections.remove(project) {
            self.expanded_hidden_sections.insert(project.clone());
        }
    }

    /// A project added again has its old id, so it would come back as it was left.
    pub(super) fn forget_projects_but(&mut self, is_kept: impl Fn(&ProjectId) -> bool) {
        self.collapsed_while_filtering.retain(&is_kept);
        self.expanded_hidden_sections.retain(&is_kept);
    }

    /// A new text drops the collapses made under the last one.
    pub(crate) fn set_filter_text(&mut self, text: String) {
        if trimmed_of_all_whitespace(&text) != self.matched_text() {
            self.collapsed_while_filtering.clear();
        }
        self.filter_text = text;
    }

    /// The worktrees with a row drawn, every project's in turn.
    pub(crate) fn shown_rows<'a>(&self, workspace: &'a SavedWorkspace) -> Vec<&'a WorktreeId> {
        self.entries(workspace)
            .iter()
            .flat_map(ListingEntry::shown_worktrees)
            .map(Worktree::id)
            .collect()
    }

    pub(super) fn entries<'a>(&self, workspace: &'a SavedWorkspace) -> Vec<ListingEntry<'a>> {
        let text = self.matched_text();
        let is_filtering = self.is_filtering();
        workspace
            .projects
            .iter()
            .filter_map(|project| {
                let mut listed: Vec<&Worktree> = workspace.worktrees_of(project.id()).collect();
                if is_filtering && !folded_contains(&project.name(), text) {
                    listed.retain(|worktree| {
                        folded_contains(&worktree.name(), text)
                            || folded_contains(&workspace.display_name_of(worktree), text)
                    });
                    if listed.is_empty() {
                        return None;
                    }
                }
                let (hidden, worktrees) = listed
                    .into_iter()
                    .partition(|worktree| workspace.is_hidden(worktree));
                let is_expanded = if is_filtering {
                    !self.collapsed_while_filtering.contains(project.id())
                } else {
                    project.is_expanded
                };
                Some(ListingEntry {
                    project,
                    worktrees,
                    hidden,
                    is_expanded,
                    is_hidden_section_expanded: self
                        .expanded_hidden_sections
                        .contains(project.id()),
                })
            })
            .collect()
    }
}

/// What the list says in place of rows, `None` while it shows some.
pub(super) fn empty_message(has_projects: bool, entries_shown: usize) -> Option<String> {
    if !has_projects {
        Some(t!("sidebar-no-projects"))
    } else if entries_shown == 0 {
        Some(t!("sidebar-nothing-matches"))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn workspace() -> SavedWorkspace {
        let widgets = Project::new(Path::new("/code/widgets"));
        let mut site = Project::new(Path::new("/code/site"));
        site.is_expanded = false;
        let row = |project: &Project, folder: &str, branch: &str, is_primary: bool| {
            let mut worktree =
                Worktree::new(Path::new(folder), project.id().clone(), "a".to_owned());
            worktree.branch = Some(branch.to_owned());
            worktree.is_primary = is_primary;
            worktree
        };
        let mut workspace = SavedWorkspace {
            worktrees: vec![
                row(&widgets, "/code/widgets", "main", true),
                row(&widgets, "/code/w-cafe", "feat/café", false),
                row(&widgets, "/code/w-old", "old", false),
                row(&site, "/code/site", "main", true),
            ],
            projects: vec![widgets, site],
            ..SavedWorkspace::default()
        };
        workspace
            .hidden_worktree_ids
            .insert(WorktreeId::new("/code/w-old"));
        workspace
            .custom_worktree_names
            .insert(WorktreeId::new("/code/w-old"), "Legacy".to_owned());
        workspace
    }

    fn branches(worktrees: &[&Worktree]) -> Vec<String> {
        worktrees.iter().map(|it| it.name()).collect()
    }

    #[test]
    fn a_hidden_worktree_is_listed_in_its_projects_hidden_section_collapsed_until_toggled() {
        let workspace = workspace();
        let mut state = ListingState::default();
        let entries = state.entries(&workspace);
        assert_eq!(branches(&entries[0].worktrees), ["main", "feat/café"]);
        assert_eq!(branches(&entries[0].hidden), ["old"]);
        assert!(entries[0].shows_hidden_section_row());
        assert!(!entries[0].shows_hidden_worktrees());

        state.toggle_hidden_section(workspace.projects[0].id());

        assert!(state.entries(&workspace)[0].shows_hidden_worktrees());
    }

    #[test]
    fn a_main_worktree_a_hand_edited_file_marks_hidden_is_listed_with_the_rest() {
        let mut workspace = workspace();
        let main = &WorktreeId::new("/code/widgets").to_path_buf();
        workspace.hidden_worktree_ids.insert(WorktreeId::new(main));

        let entries = ListingState::default().entries(&workspace);

        assert_eq!(branches(&entries[0].worktrees), ["main", "feat/café"]);
        assert_eq!(branches(&entries[0].hidden), ["old"]);
    }

    #[test]
    fn a_filter_keeps_every_row_of_a_project_it_names_and_only_matching_rows_of_others() {
        let workspace = workspace();
        let mut state = ListingState::default();
        state.set_filter_text(" CAFE ".to_owned());
        let entries = state.entries(&workspace);
        assert_eq!(entries.len(), 1);
        assert_eq!(branches(&entries[0].worktrees), ["feat/café"]);
        assert!(entries[0].hidden.is_empty());

        state.set_filter_text("site".to_owned());
        let entries = state.entries(&workspace);
        assert_eq!(entries.len(), 1);
        assert!(entries[0].is_expanded);
    }

    #[test]
    fn a_filter_finds_a_hidden_row_by_its_custom_name_and_leaves_the_section_collapsed() {
        let workspace = workspace();
        let mut state = ListingState::default();
        state.set_filter_text("legacy".to_owned());
        let entries = state.entries(&workspace);
        assert_eq!(branches(&entries[0].hidden), ["old"]);
        assert!(entries[0].shows_hidden_section_row());
        assert!(!entries[0].shows_hidden_worktrees());
    }

    #[test]
    fn forgetting_a_project_drops_its_collapse_and_its_open_hidden_section_and_no_others() {
        let (gone, kept) = (ProjectId::new("/gone"), ProjectId::new("/kept"));
        let mut state = ListingState::default();
        for project in [&gone, &kept] {
            state.toggle_while_filtering(project);
            state.toggle_hidden_section(project);
        }

        state.forget_projects_but(|project| *project == kept);

        let only_kept = BTreeSet::from([kept]);
        assert_eq!(state.collapsed_while_filtering, only_kept);
        assert_eq!(state.expanded_hidden_sections, only_kept);
    }

    #[test]
    fn a_collapse_under_one_filter_text_lasts_until_the_text_changes() {
        let workspace = workspace();
        let widgets = workspace.projects[0].id().clone();
        let mut state = ListingState::default();
        state.set_filter_text("main".to_owned());
        state.toggle_while_filtering(&widgets);
        assert!(!state.entries(&workspace)[0].is_expanded);

        state.set_filter_text("main ".to_owned());
        assert!(!state.entries(&workspace)[0].is_expanded);
        state.set_filter_text("mai".to_owned());
        assert!(state.entries(&workspace)[0].is_expanded);
    }

    #[test]
    fn the_list_says_there_are_no_projects_or_that_nothing_matches() {
        assert_eq!(empty_message(false, 0), Some(t!("sidebar-no-projects")));
        assert_eq!(empty_message(true, 0), Some(t!("sidebar-nothing-matches")));
        assert_eq!(empty_message(true, 2), None);
    }
}
