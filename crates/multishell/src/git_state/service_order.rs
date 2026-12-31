//! What the services are asked of each project, whichever machine it is on.

use multishell_core::model::project::Project;
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_services::{
    MachineFolder, ServiceOrder, ServicePanel, ServiceProject, ServiceWorktree,
};

use super::{rows_in_view, shown_service_page};
use crate::sidebar::ListingState;

/// Every project, one whose host is away too: the services are asked from here.
/// `in_view` is the worktree the panel is on.
pub(super) fn service_order(
    workspace: &SavedWorkspace,
    is_frontmost: bool,
    listing: &ListingState,
    in_view: Option<&WorktreeId>,
    opened_runs: Vec<String>,
) -> ServiceOrder {
    let rows = rows_in_view(workspace, listing);
    let ordered = |project: &Project| ServiceProject {
        place: MachineFolder {
            host: project.host.clone(),
            folder: project.id().to_path_buf(),
        },
        // The user's own settings decide, never the repository's file.
        integrations: ServiceIntegration::ALL
            .iter()
            .copied()
            .filter(|it| project.settings.enables(*it))
            .collect(),
        worktrees: workspace
            .worktrees_of(project.id())
            .map(|worktree| ServiceWorktree {
                folder: worktree.id().to_path_buf(),
                branch: worktree.branch.clone(),
                is_in_view: rows.contains(worktree.id()),
            })
            .collect(),
    };
    ServiceOrder {
        projects: workspace.projects.iter().map(ordered).collect(),
        is_frontmost,
        panel: in_view.map(|worktree| ServicePanel {
            worktree: worktree.to_path_buf(),
            page: shown_service_page(workspace),
            opened_runs,
        }),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use multishell_core::model::worktree::Worktree;
    use multishell_core::shared::files_panel::{FilesPanelMode, ServicePage};

    use super::*;

    fn worktree(folder: &str, project: &Project) -> Worktree {
        let folder = Path::new(folder);
        Worktree::new(folder, project.id().clone(), "abc".to_owned())
    }

    fn ordered(workspace: &SavedWorkspace) -> ServiceOrder {
        let in_view = workspace.selected_worktree_id.as_ref();
        service_order(
            workspace,
            true,
            &ListingState::default(),
            in_view,
            Vec::new(),
        )
    }

    #[test]
    fn a_project_is_asked_of_for_the_rows_drawn_and_the_integrations_turned_on() {
        let mut collapsed = Project::new(Path::new("/code/widgets"));
        collapsed.is_expanded = false;
        let turned_off = ServiceIntegration::CircleCi;
        collapsed.settings.set_integration(turned_off, false);
        let workspace = SavedWorkspace {
            worktrees: vec![
                worktree("/code/widgets-feat", &collapsed),
                worktree("/code/widgets-fix", &collapsed),
            ],
            selected_worktree_id: Some(WorktreeId::new("/code/widgets-fix")),
            projects: vec![collapsed],
            ..SavedWorkspace::default()
        };

        let project = &ordered(&workspace).projects[0];

        assert_eq!(project.integrations, [ServiceIntegration::GitHub]);
        let rows = project.worktrees.iter();
        assert_eq!(
            rows.map(|it| it.is_in_view).collect::<Vec<_>>(),
            [false, true]
        );
    }

    #[test]
    fn one_order_holds_the_projects_of_every_machine_each_naming_its_own() {
        let mut there = Project::new(Path::new("/srv/app"));
        there.host = Some("build-box".to_owned());
        let workspace = SavedWorkspace {
            projects: vec![Project::new(Path::new("/code/widgets")), there],
            ..SavedWorkspace::default()
        };

        let places: Vec<(Option<String>, PathBuf)> = ordered(&workspace)
            .projects
            .into_iter()
            .map(|it| (it.place.host, it.place.folder))
            .collect();

        assert_eq!(
            places,
            [
                (None, PathBuf::from("/code/widgets")),
                (Some("build-box".to_owned()), PathBuf::from("/srv/app")),
            ]
        );
    }

    #[test]
    fn the_panel_names_the_services_page_it_shows_and_none_while_it_is_shut() {
        let page = |shows_files_panel, files_panel_mode| {
            let workspace = SavedWorkspace {
                shows_files_panel,
                files_panel_mode,
                selected_worktree_id: Some(WorktreeId::new("/code/widgets")),
                ..SavedWorkspace::default()
            };
            ordered(&workspace).panel.unwrap().page
        };

        assert_eq!(
            page(true, FilesPanelMode::CiRuns),
            Some(ServicePage::CiRuns)
        );
        assert_eq!(
            page(true, FilesPanelMode::PullRequest),
            Some(ServicePage::PullRequest)
        );
        assert_eq!(page(true, FilesPanelMode::Files), None);
        assert_eq!(page(false, FilesPanelMode::CiRuns), None);
    }
}
