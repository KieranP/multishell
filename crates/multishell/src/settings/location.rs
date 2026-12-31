//! Where the Settings window is: whose settings, which page, and which part
//! of a page split because it would not fit the window (docs/design/settings/window-and-pages.md).

use multishell_core::model::project::ProjectId;
use multishell_daemon::control::ControlSettingsPage;

/// Whose settings the window shows: those every project follows, or one
/// project's own overrides of them.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SettingsScope {
    AllProjects,
    Project(ProjectId),
}

/// A page in the window's sidebar. Some exist in one scope only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum SettingsPage {
    Actions,
    Agents,
    Appearance,
    General,
    Hooks,
    Integrations,
    Notifications,
    Shortcuts,
    Terminal,
    Worktrees,
}

const ALL_PROJECTS_ORDER: [SettingsPage; 7] = [
    SettingsPage::General,
    SettingsPage::Worktrees,
    SettingsPage::Terminal,
    SettingsPage::Agents,
    SettingsPage::Notifications,
    SettingsPage::Appearance,
    SettingsPage::Shortcuts,
];
const PROJECT_ORDER: [SettingsPage; 7] = [
    SettingsPage::General,
    SettingsPage::Worktrees,
    SettingsPage::Hooks,
    SettingsPage::Terminal,
    SettingsPage::Agents,
    SettingsPage::Actions,
    SettingsPage::Integrations,
];

impl SettingsPage {
    /// The sidebar's pages for `scope`, in the order it lists them.
    pub(super) fn pages(scope: &SettingsScope) -> &'static [SettingsPage] {
        match scope {
            SettingsScope::AllProjects => &ALL_PROJECTS_ORDER,
            SettingsScope::Project(_) => &PROJECT_ORDER,
        }
    }

    /// What selecting the page shows in `scope`: one section, its parts, or
    /// none where the scope has no such page.
    pub(super) fn sections(self, scope: &SettingsScope) -> &'static [SettingsSection] {
        use SettingsSection as S;
        let is_all_projects = *scope == SettingsScope::AllProjects;
        match (self, is_all_projects) {
            (SettingsPage::Actions, false) => &[S::Actions],
            (SettingsPage::Agents, true) => &[S::AgentSettings, S::AgentHooks],
            (SettingsPage::Agents, false) => &[S::Agents],
            (SettingsPage::Appearance, true) => &[S::Appearance],
            (SettingsPage::General, _) => &[S::General],
            (SettingsPage::Hooks, false) => &[S::HooksCreate, S::HooksDelete, S::HooksEnvironment],
            (SettingsPage::Integrations, false) => &[S::Integrations],
            (SettingsPage::Notifications, true) => &[S::Notifications],
            (SettingsPage::Shortcuts, true) => &[
                S::ShortcutsFile,
                S::ShortcutsEdit,
                S::ShortcutsView,
                S::ShortcutsTerminal,
            ],
            (SettingsPage::Terminal, _) => &[S::Terminal],
            (SettingsPage::Worktrees, true) => &[S::WorktreesNew, S::WorktreesExisting],
            (SettingsPage::Worktrees, false) => &[S::Worktrees],
            (
                SettingsPage::Actions
                | SettingsPage::Appearance
                | SettingsPage::Hooks
                | SettingsPage::Integrations
                | SettingsPage::Notifications
                | SettingsPage::Shortcuts,
                _,
            ) => &[],
        }
    }

    /// The words `--page` takes for the page in `scope`: one per section, and
    /// a split page's own word, which opens its first part, ahead of its parts'.
    fn control_pages(self, scope: &SettingsScope) -> Vec<ControlSettingsPage> {
        let sections = self.sections(scope);
        let words = sections.iter().map(|section| section.control_page());
        let whole_page_word = ControlSettingsPage::ALL.iter().copied().find(|word| {
            let section = SettingsSection::of_control_page(*word);
            section.page() == self && !section.is_part()
        });
        match whole_page_word {
            Some(whole) if sections.iter().any(|it| it.is_part()) => {
                std::iter::once(whole).chain(words).collect()
            }
            _ => words.collect(),
        }
    }
}

/// What the window's detail shows: a page, or one part of a split page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SettingsSection {
    Actions,
    AgentHooks,
    /// A project's agent overrides, its whole Agents page.
    Agents,
    /// The preferred agent and Auto Rename, All Projects' first Agents part.
    AgentSettings,
    Appearance,
    General,
    HooksCreate,
    HooksDelete,
    HooksEnvironment,
    Integrations,
    Notifications,
    ShortcutsEdit,
    ShortcutsFile,
    ShortcutsTerminal,
    ShortcutsView,
    Terminal,
    /// A project's worktree overrides, its whole Worktrees page.
    Worktrees,
    WorktreesExisting,
    WorktreesNew,
}

impl SettingsSection {
    /// One of a split page's parts, listed under its page in the sidebar.
    pub(super) fn is_part(self) -> bool {
        use SettingsSection as S;
        match self {
            S::AgentHooks
            | S::AgentSettings
            | S::HooksCreate
            | S::HooksDelete
            | S::HooksEnvironment
            | S::ShortcutsEdit
            | S::ShortcutsFile
            | S::ShortcutsTerminal
            | S::ShortcutsView
            | S::WorktreesExisting
            | S::WorktreesNew => true,
            S::Actions
            | S::Agents
            | S::Appearance
            | S::General
            | S::Integrations
            | S::Notifications
            | S::Terminal
            | S::Worktrees => false,
        }
    }

    pub(super) fn page(self) -> SettingsPage {
        use SettingsSection as S;
        match self {
            S::Actions => SettingsPage::Actions,
            S::AgentHooks | S::Agents | S::AgentSettings => SettingsPage::Agents,
            S::Appearance => SettingsPage::Appearance,
            S::General => SettingsPage::General,
            S::HooksCreate | S::HooksDelete | S::HooksEnvironment => SettingsPage::Hooks,
            S::Integrations => SettingsPage::Integrations,
            S::Notifications => SettingsPage::Notifications,
            S::ShortcutsEdit | S::ShortcutsFile | S::ShortcutsTerminal | S::ShortcutsView => {
                SettingsPage::Shortcuts
            }
            S::Terminal => SettingsPage::Terminal,
            S::Worktrees | S::WorktreesExisting | S::WorktreesNew => SettingsPage::Worktrees,
        }
    }

    /// One case a word, both ways, so a new section cannot miss its word.
    pub(super) fn control_page(self) -> ControlSettingsPage {
        use ControlSettingsPage as C;
        use SettingsSection as S;
        match self {
            S::Actions => C::Actions,
            S::AgentHooks => C::AgentHooks,
            S::Agents => C::Agents,
            S::AgentSettings => C::AgentSettings,
            S::Appearance => C::Appearance,
            S::General => C::General,
            S::HooksCreate => C::HooksCreate,
            S::HooksDelete => C::HooksDelete,
            S::HooksEnvironment => C::HooksEnvironment,
            S::Integrations => C::Integrations,
            S::Notifications => C::Notifications,
            S::ShortcutsEdit => C::ShortcutsEdit,
            S::ShortcutsFile => C::ShortcutsFile,
            S::ShortcutsTerminal => C::ShortcutsTerminal,
            S::ShortcutsView => C::ShortcutsView,
            S::Terminal => C::Terminal,
            S::Worktrees => C::Worktrees,
            S::WorktreesExisting => C::WorktreesExisting,
            S::WorktreesNew => C::WorktreesNew,
        }
    }

    fn of_control_page(page: ControlSettingsPage) -> SettingsSection {
        use ControlSettingsPage as C;
        use SettingsSection as S;
        match page {
            C::Actions => S::Actions,
            C::AgentHooks => S::AgentHooks,
            C::Agents => S::Agents,
            C::AgentSettings => S::AgentSettings,
            C::Appearance => S::Appearance,
            C::General => S::General,
            C::HooksCreate => S::HooksCreate,
            C::HooksDelete => S::HooksDelete,
            C::HooksEnvironment => S::HooksEnvironment,
            C::Integrations => S::Integrations,
            C::Notifications => S::Notifications,
            C::ShortcutsEdit => S::ShortcutsEdit,
            C::ShortcutsFile => S::ShortcutsFile,
            C::ShortcutsTerminal => S::ShortcutsTerminal,
            C::ShortcutsView => S::ShortcutsView,
            C::Terminal => S::Terminal,
            C::Worktrees => S::Worktrees,
            C::WorktreesExisting => S::WorktreesExisting,
            C::WorktreesNew => S::WorktreesNew,
        }
    }
}

/// Where the window is: whose settings, and which section of them.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SettingsLocation {
    pub(crate) scope: SettingsScope,
    pub(crate) section: SettingsSection,
}

impl SettingsLocation {
    /// Where Settings opens, and where a closed window returns to.
    pub(super) const START: SettingsLocation =
        SettingsLocation::all_projects(SettingsSection::General);

    pub(super) const fn all_projects(section: SettingsSection) -> SettingsLocation {
        SettingsLocation {
            scope: SettingsScope::AllProjects,
            section,
        }
    }

    /// Whether the sidebar row of `page` is selected: a whole page's, never
    /// a split page's own row, whose parts take the selection.
    pub(super) fn selects(&self, page: SettingsPage) -> bool {
        !self.section.is_part() && self.section.page() == page
    }

    /// Whether the sidebar lists a split page's parts: only while one is open.
    pub(super) fn shows_parts_of(&self, page: SettingsPage) -> bool {
        self.section.page() == page
    }

    /// The section `offset` rows down the sidebar's `pages`, held to the first
    /// and last. A closed split page's row opens its first part.
    pub(super) fn stepped(&self, offset: isize, pages: &[SettingsPage]) -> SettingsLocation {
        let sections: Vec<SettingsSection> = pages
            .iter()
            .flat_map(|page| {
                let sections = page.sections(&self.scope);
                let shown = if self.shows_parts_of(*page) {
                    sections.len()
                } else {
                    sections.len().min(1)
                };
                sections.iter().take(shown).copied()
            })
            .collect();
        let Some(last) = sections.len().checked_sub(1) else {
            return self.clone();
        };
        let start = match sections.iter().position(|it| *it == self.section) {
            Some(index) => index as isize,
            None if offset > 0 => -1,
            None => last as isize + 1,
        };
        let next = (start + offset).clamp(0, last as isize) as usize;
        SettingsLocation {
            scope: self.scope.clone(),
            section: sections.get(next).copied().unwrap_or(self.section),
        }
    }

    /// The same page in another scope where it has one; General where not.
    pub(crate) fn moved_to(&self, scope: SettingsScope) -> SettingsLocation {
        let sections = self.section.page().sections(&scope);
        let section = if sections.contains(&self.section) {
            self.section
        } else {
            sections
                .first()
                .copied()
                .unwrap_or(SettingsSection::General)
        };
        SettingsLocation { scope, section }
    }
}

/// The section a `--page` word opens in `scope`: a split page's own word
/// opens its first part; a word the scope lacks lists the words it has.
pub(crate) fn section_for_control_page(
    page: ControlSettingsPage,
    scope: &SettingsScope,
) -> Result<SettingsSection, Vec<ControlSettingsPage>> {
    let asked = SettingsSection::of_control_page(page);
    let sections = asked.page().sections(scope);
    if sections.contains(&asked) {
        return Ok(asked);
    }
    match sections.first() {
        Some(first) if !asked.is_part() => Ok(*first),
        _ => Err(SettingsPage::pages(scope)
            .iter()
            .flat_map(|page| page.control_pages(scope))
            .collect()),
    }
}

#[cfg(test)]
mod tests {
    use SettingsSection as S;
    use multishell_core::shared::command_word::CommandWord;

    use super::*;

    fn project() -> SettingsScope {
        SettingsScope::Project(ProjectId::new("/repo"))
    }

    fn at(scope: SettingsScope, section: SettingsSection) -> SettingsLocation {
        SettingsLocation { scope, section }
    }

    #[test]
    fn each_scope_lists_its_own_pages_in_the_windows_order() {
        use SettingsPage as P;
        assert_eq!(
            SettingsPage::pages(&SettingsScope::AllProjects),
            [
                P::General,
                P::Worktrees,
                P::Terminal,
                P::Agents,
                P::Notifications,
                P::Appearance,
                P::Shortcuts
            ]
        );
        assert_eq!(
            SettingsPage::pages(&project()),
            [
                P::General,
                P::Worktrees,
                P::Hooks,
                P::Terminal,
                P::Agents,
                P::Actions,
                P::Integrations
            ]
        );
    }

    #[test]
    fn every_listed_page_has_something_to_show_and_every_other_has_nothing() {
        use SettingsPage as P;
        let every = [
            P::Actions,
            P::Agents,
            P::Appearance,
            P::General,
            P::Hooks,
            P::Integrations,
            P::Notifications,
            P::Shortcuts,
            P::Terminal,
            P::Worktrees,
        ];
        for scope in [SettingsScope::AllProjects, project()] {
            let listed = SettingsPage::pages(&scope);
            for page in every {
                assert_eq!(
                    page.sections(&scope).is_empty(),
                    !listed.contains(&page),
                    "{page:?} in {scope:?}"
                );
            }
        }
    }

    #[test]
    fn only_some_pages_split_into_parts_and_shortcuts_is_all_projects_alone() {
        let all = SettingsScope::AllProjects;
        assert_eq!(
            SettingsPage::Agents.sections(&all),
            [S::AgentSettings, S::AgentHooks]
        );
        assert_eq!(SettingsPage::Agents.sections(&project()), [S::Agents]);
        assert!(SettingsPage::Shortcuts.sections(&project()).is_empty());
        assert_eq!(
            SettingsPage::Hooks.sections(&project()),
            [S::HooksCreate, S::HooksDelete, S::HooksEnvironment]
        );
    }

    #[test]
    fn a_page_both_scopes_have_is_kept_across_a_scope_change() {
        let general = at(project(), S::General);
        assert_eq!(
            general.moved_to(SettingsScope::AllProjects),
            SettingsLocation::START
        );
        let terminal = at(SettingsScope::AllProjects, S::Terminal);
        assert_eq!(terminal.moved_to(project()), at(project(), S::Terminal));
    }

    #[test]
    fn a_split_page_lands_on_its_first_part_and_either_part_on_the_whole_page() {
        let all = SettingsScope::AllProjects;
        assert_eq!(
            at(project(), S::Agents).moved_to(all.clone()),
            at(all.clone(), S::AgentSettings)
        );
        assert_eq!(
            at(all.clone(), S::AgentHooks).moved_to(project()),
            at(project(), S::Agents)
        );
        assert_eq!(
            at(project(), S::Worktrees).moved_to(all.clone()),
            at(all.clone(), S::WorktreesNew)
        );
        assert_eq!(
            at(all, S::WorktreesExisting).moved_to(project()),
            at(project(), S::Worktrees)
        );
    }

    #[test]
    fn a_page_the_other_scope_lacks_falls_back_to_general() {
        assert_eq!(
            at(project(), S::HooksCreate).moved_to(SettingsScope::AllProjects),
            SettingsLocation::START
        );
        assert_eq!(
            at(SettingsScope::AllProjects, S::Appearance).moved_to(project()),
            at(project(), S::General)
        );
    }

    #[test]
    fn another_project_keeps_the_page_and_part_shown() {
        let other = SettingsScope::Project(ProjectId::new("/other"));
        assert_eq!(
            at(project(), S::HooksDelete).moved_to(other.clone()),
            at(other, S::HooksDelete)
        );
    }

    #[test]
    fn a_split_pages_parts_show_only_while_that_page_is_open() {
        let general = SettingsLocation::START;
        assert!(!general.shows_parts_of(SettingsPage::Agents));
        let part = at(SettingsScope::AllProjects, S::ShortcutsTerminal);
        assert!(part.shows_parts_of(SettingsPage::Shortcuts));
        assert!(!part.shows_parts_of(SettingsPage::Agents));
    }

    #[test]
    fn the_arrows_step_through_the_rows_listed_and_stop_at_either_end() {
        let general = SettingsLocation::START;
        let pages = SettingsPage::pages(&SettingsScope::AllProjects);
        assert_eq!(general.stepped(-1, pages), general);
        assert_eq!(general.stepped(3, pages).section, S::AgentSettings);
        assert_eq!(general.stepped(4, pages).section, S::Notifications);
        assert_eq!(general.stepped(99, pages).section, S::ShortcutsFile);
        let agent_settings = at(SettingsScope::AllProjects, S::AgentSettings);
        assert_eq!(agent_settings.stepped(1, pages).section, S::AgentHooks);
    }

    #[test]
    fn an_arrow_onto_a_split_page_whose_parts_are_hidden_opens_its_first_part() {
        let notifications = at(SettingsScope::AllProjects, S::Notifications);
        let all_pages = SettingsPage::pages(&SettingsScope::AllProjects);
        assert_eq!(
            notifications.stepped(-1, all_pages).section,
            S::AgentSettings
        );
        let terminal = at(project(), S::Terminal);
        assert_eq!(
            terminal
                .stepped(-1, SettingsPage::pages(&project()))
                .section,
            S::HooksCreate
        );
    }

    #[test]
    fn the_arrows_step_onto_the_listed_pages_when_a_search_hides_the_selected_one() {
        let general = SettingsLocation::START;
        let appearance = [SettingsPage::Appearance];
        assert_eq!(general.stepped(1, &appearance).section, S::Appearance);
        assert_eq!(general.stepped(-1, &appearance).section, S::Appearance);
        let shown = at(SettingsScope::AllProjects, S::Appearance);
        let pages = [SettingsPage::General, SettingsPage::Appearance];
        assert_eq!(shown.stepped(-1, &pages).section, S::General);
    }

    #[test]
    fn a_page_row_is_selected_only_for_a_whole_page_and_never_for_its_parts() {
        assert!(SettingsLocation::START.selects(SettingsPage::General));
        let hooks = at(SettingsScope::AllProjects, S::AgentHooks);
        assert!(!hooks.selects(SettingsPage::Agents));
        assert!(at(project(), S::Agents).selects(SettingsPage::Agents));
    }

    #[test]
    fn every_command_line_word_names_one_section_and_back() {
        for &page in ControlSettingsPage::ALL {
            assert_eq!(SettingsSection::of_control_page(page).control_page(), page);
        }
    }

    #[test]
    fn a_split_pages_own_word_opens_its_first_part_and_a_part_the_scope_lacks_is_refused() {
        let all = SettingsScope::AllProjects;
        assert_eq!(
            section_for_control_page(ControlSettingsPage::Worktrees, &all),
            Ok(S::WorktreesNew)
        );
        assert_eq!(
            section_for_control_page(ControlSettingsPage::Agents, &all),
            Ok(S::AgentSettings)
        );
        assert_eq!(
            section_for_control_page(ControlSettingsPage::WorktreesNew, &project()),
            Err(SettingsPage::pages(&project())
                .iter()
                .flat_map(|page| page.control_pages(&project()))
                .collect())
        );
    }

    #[test]
    fn a_refusal_lists_a_split_pages_own_word_ahead_of_its_parts() {
        let words: Vec<&str> = SettingsPage::Worktrees
            .control_pages(&SettingsScope::AllProjects)
            .into_iter()
            .map(ControlSettingsPage::word)
            .collect();
        assert_eq!(words, ["worktrees", "worktrees-new", "worktrees-existing"]);
        let hooks: Vec<&str> = SettingsPage::Hooks
            .control_pages(&project())
            .into_iter()
            .map(ControlSettingsPage::word)
            .collect();
        assert_eq!(hooks, ["hooks-create", "hooks-delete", "hooks-environment"]);
    }
}
