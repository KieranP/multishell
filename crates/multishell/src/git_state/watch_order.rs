//! What each host's daemon is told to watch of the projects on it.

use std::path::{Path, PathBuf};

use multishell_core::model::project::{HostName, Project};
use multishell_core::model::settings::WorktreeSettings;
use multishell_core::model::tabs::TabRef;
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_daemon::{GitWatchOrder, WatchedProject, WatchedWorktree};
use multishell_git::StatusCounting;

use super::rows_in_view;
use crate::files_panel::PanelPage;
use crate::sidebar::ListingState;

/// A row being written is asked nothing new, and read at once when it no longer is.
pub(super) fn mark_written(order: &mut GitWatchOrder, is_being_written: impl Fn(&Path) -> bool) {
    for worktree in order.projects.iter_mut().flat_map(|it| &mut it.worktrees) {
        worktree.is_being_written = is_being_written(&worktree.folder);
    }
}

/// Whether the panel, open on `page`, or an All changes tab shows `worktree`'s files.
pub(super) fn shows_files_of(
    workspace: &SavedWorkspace,
    worktree: &WorktreeId,
    page: Option<PanelPage>,
) -> bool {
    let is_all_changes = |tab: &TabRef| matches!(tab, TabRef::AllChanges(_));
    page.is_some_and(PanelPage::follows_files)
        || workspace.shown_tabs(worktree).iter().any(is_all_changes)
}

/// This machine, each host a project names, and each one sent an order before,
/// which an empty order then stops watching a removed project.
pub(super) fn ordered_hosts<'a>(
    workspace: &SavedWorkspace,
    sent: impl Iterator<Item = &'a Option<HostName>>,
) -> Vec<Option<HostName>> {
    let mut hosts: Vec<Option<HostName>> = workspace
        .projects
        .iter()
        .filter_map(|project| project.host.clone())
        .map(Some)
        .chain(sent.cloned())
        .collect();
    hosts.push(None);
    hosts.sort();
    hosts.dedup();
    hosts
}

/// What the daemon is told of a project from its settings in force.
#[derive(Default)]
pub(super) struct ProjectOrders {
    default_branch_override: Option<String>,
    /// Where the app makes its worktrees.
    worktree_folder: Option<PathBuf>,
}

impl ProjectOrders {
    pub(super) fn of(
        in_force: &Project,
        defaults: &WorktreeSettings,
        home: Option<&Path>,
    ) -> ProjectOrders {
        let settings = in_force.settings.effective_worktree_settings(defaults);
        let folder = settings.worktree_container(&in_force.name(), in_force.folder(), home);
        ProjectOrders {
            default_branch_override: in_force.settings.default_branch.clone(),
            worktree_folder: Some(folder),
        }
    }

    fn makes_worktrees_around(&self, worktree: &WorktreeId) -> bool {
        self.worktree_folder
            .as_ref()
            .is_some_and(|folder| worktree.as_path() != folder && worktree.starts_with(folder))
    }
}

/// Every project on `host` and its worktrees; a row is wanted where the
/// sidebar or the board shows it, it is selected, or a checkout there would move it.
pub(super) fn watch_order(
    workspace: &SavedWorkspace,
    host: Option<&str>,
    is_frontmost: bool,
    listing: &ListingState,
    is_board_shown: bool,
    orders_of: &dyn Fn(&Project) -> ProjectOrders,
) -> GitWatchOrder {
    let in_view = rows_in_view(workspace, listing);
    let is_on_board =
        |worktree: &WorktreeId| is_board_shown && workspace.sessions_in(worktree).next().is_some();
    let projects = workspace
        .projects
        .iter()
        .filter(|project| project.host.as_deref() == host)
        .map(|project| {
            let orders = orders_of(project);
            let watched = |worktree: &Worktree| {
                let is_in_view = in_view.contains(worktree.id());
                WatchedWorktree {
                    folder: worktree.id().to_path_buf(),
                    branch: worktree.branch.clone(),
                    is_primary: worktree.is_primary,
                    is_bare: worktree.is_bare,
                    is_wanted: worktree.is_primary || is_in_view || is_on_board(worktree.id()),
                    is_being_written: false,
                    is_in_worktree_folder: orders.makes_worktrees_around(worktree.id()),
                }
            };
            WatchedProject {
                folder: project.id().to_path_buf(),
                worktrees: workspace.worktrees_of(project.id()).map(watched).collect(),
                default_branch_override: orders.default_branch_override,
            }
        })
        .collect();
    GitWatchOrder {
        projects,
        counting: StatusCounting {
            indicator: workspace.git_status_indicator,
            algorithm: workspace.diff_algorithm,
        },
        is_frontmost,
        read_behind: None,
    }
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::ProjectId;
    use multishell_core::model::session::TerminalSession;

    use super::super::tests::worktree;
    use super::*;

    #[test]
    fn a_worktrees_files_are_shown_by_a_page_that_follows_them_or_an_all_changes_tab_in_front() {
        use multishell_core::store::{StateFile, WorkspaceStore};
        let kept = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(kept.path().join("state.json")));
        let folder = PathBuf::from("/code/widgets");
        store.add_project(&folder, None);
        let worktree = Worktree::new(&folder, ProjectId::new(&folder), "abc".to_owned());
        store.replace_worktrees(
            vec![worktree],
            &ProjectId::new(&folder),
            &Default::default(),
        );

        for (page, shows_files) in [
            (Some(PanelPage::Files), true),
            (Some(PanelPage::Changes), true),
            (Some(PanelPage::Search), true),
            (Some(PanelPage::Review), false),
            (Some(PanelPage::PullRequest), false),
            (Some(PanelPage::CiRuns), false),
            (None, false),
        ] {
            let workspace = store.workspace();
            assert_eq!(
                shows_files_of(workspace, &WorktreeId::new(&folder), page),
                shows_files,
                "{page:?}"
            );
        }
        store
            .open_all_changes_tab(&WorktreeId::new(&folder))
            .unwrap();
        assert!(shows_files_of(
            store.workspace(),
            &WorktreeId::new(&folder),
            None
        ));
        store
            .open_file_tab("a.txt", &WorktreeId::new(&folder))
            .unwrap();
        assert!(!shows_files_of(
            store.workspace(),
            &WorktreeId::new(&folder),
            None
        ));
    }

    #[test]
    fn a_collapsed_projects_rows_are_wanted_only_where_primary_or_selected() {
        let mut collapsed = Project::new(Path::new("/code/widgets"));
        collapsed.is_expanded = false;
        let open = Project::new(Path::new("/code/site"));
        let workspace = SavedWorkspace {
            worktrees: vec![
                worktree("/code/widgets", &collapsed, true),
                worktree("/code/widgets-feat", &collapsed, false),
                worktree("/code/widgets-fix", &collapsed, false),
                worktree("/code/site-docs", &open, false),
            ],
            selected_worktree_id: Some(WorktreeId::new("/code/widgets-fix")),
            projects: vec![collapsed, open],
            ..SavedWorkspace::default()
        };

        let order = watch_order(
            &workspace,
            None,
            true,
            &ListingState::default(),
            false,
            &|_| ProjectOrders::default(),
        );

        let wanted: Vec<(&Path, bool)> = order
            .projects
            .iter()
            .flat_map(|project| &project.worktrees)
            .map(|it| (it.folder.as_path(), it.is_wanted))
            .collect();
        assert_eq!(
            wanted,
            [
                (Path::new("/code/widgets"), true),
                (Path::new("/code/widgets-feat"), false),
                (Path::new("/code/widgets-fix"), true),
                (Path::new("/code/site-docs"), true),
            ]
        );
        assert!(order.is_frontmost);
    }

    #[test]
    fn rows_the_filter_the_hidden_section_or_the_board_shows_are_wanted_in_a_collapsed_project() {
        let mut collapsed = Project::new(Path::new("/code/widgets"));
        collapsed.is_expanded = false;
        let mut workspace = SavedWorkspace {
            worktrees: vec![
                worktree("/code/widgets", &collapsed, true),
                worktree("/code/widgets-feat", &collapsed, false),
                worktree("/code/widgets-old", &collapsed, false),
                worktree("/code/widgets-live", &collapsed, false),
            ],
            hidden_worktree_ids: [WorktreeId::new("/code/widgets-old")].into(),
            projects: vec![collapsed],
            ..SavedWorkspace::default()
        };
        let live = WorktreeId::new("/code/widgets-live");
        workspace.sessions.push(TerminalSession::new(
            live.clone(),
            live.to_path_buf(),
            String::new(),
        ));
        let wanted = |listing: &ListingState, is_board_shown| -> Vec<bool> {
            watch_order(&workspace, None, true, listing, is_board_shown, &|_| {
                ProjectOrders::default()
            })
            .projects[0]
                .worktrees
                .iter()
                .map(|it| it.is_wanted)
                .collect()
        };
        let mut filtered = ListingState::default();
        filtered.set_filter_text("feat".to_owned());
        let mut showing_hidden = ListingState::default();
        showing_hidden.set_filter_text("widgets".to_owned());
        showing_hidden.toggle_hidden_section(&ProjectId::new("/code/widgets"));

        assert_eq!(wanted(&filtered, false), [true, true, false, false]);
        assert_eq!(wanted(&showing_hidden, false), [true, true, true, true]);
        assert_eq!(
            wanted(&ListingState::default(), true),
            [true, false, false, true]
        );
    }

    #[test]
    fn a_worktree_where_the_app_makes_them_is_told_from_one_elsewhere() {
        let project = Project::new(Path::new("/code/widgets"));
        let workspace = SavedWorkspace {
            worktrees: vec![
                worktree("/code/widgets", &project, true),
                worktree("/code/widgets.worktrees/feat", &project, false),
                worktree("/code/widgets-fix", &project, false),
            ],
            projects: vec![project],
            ..SavedWorkspace::default()
        };
        let defaults = WorktreeSettings {
            worktree_directory: "../{project}.worktrees".to_owned(),
            ..WorktreeSettings::default()
        };

        let order = watch_order(
            &workspace,
            None,
            true,
            &ListingState::default(),
            true,
            &|project| ProjectOrders::of(project, &defaults, None),
        );

        let rows = order.projects[0].worktrees.iter();
        let rows: Vec<bool> = rows.map(|it| it.is_in_worktree_folder).collect();
        assert_eq!(rows, [false, true, false]);
    }

    #[test]
    fn a_hidden_row_is_not_wanted_though_its_project_is_open() {
        let open = Project::new(Path::new("/code/site"));
        let workspace = SavedWorkspace {
            worktrees: vec![worktree("/code/site-old", &open, false)],
            hidden_worktree_ids: [WorktreeId::new("/code/site-old")].into(),
            projects: vec![open],
            ..SavedWorkspace::default()
        };

        let order = watch_order(
            &workspace,
            None,
            true,
            &ListingState::default(),
            false,
            &|_| ProjectOrders::default(),
        );

        assert!(!order.projects[0].worktrees[0].is_wanted);
    }

    #[test]
    fn each_hosts_order_holds_its_own_projects_and_no_others() {
        let mut remote = Project::new(Path::new("/srv/api"));
        remote.host = Some("build-box".to_owned());
        let workspace = SavedWorkspace {
            projects: vec![remote, Project::new(Path::new("/code/site"))],
            ..SavedWorkspace::default()
        };

        let folders = |host| -> Vec<PathBuf> {
            watch_order(
                &workspace,
                host,
                false,
                &ListingState::default(),
                false,
                &|_| ProjectOrders::default(),
            )
            .projects
            .into_iter()
            .map(|it| it.folder)
            .collect()
        };

        assert_eq!(folders(None), [Path::new("/code/site")]);
        assert_eq!(folders(Some("build-box")), [Path::new("/srv/api")]);
        assert!(folders(Some("elsewhere")).is_empty());
    }

    #[test]
    fn a_host_whose_last_project_went_is_still_sent_an_order() {
        let workspace = SavedWorkspace::default();
        let sent = [Some("build-box".to_owned())];

        let hosts = ordered_hosts(&workspace, sent.iter());

        assert_eq!(hosts, [None, Some("build-box".to_owned())]);
    }
}
