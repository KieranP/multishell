//! The project a folder is in, by its own folder and its worktrees'.

use std::path::{Path, PathBuf};

use multishell_core::model::project::ProjectId;
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::on_disk::comparable_path;

/// A folder of a project's, its own or a worktree's.
pub(crate) struct ProjectFolder {
    folder: PathBuf,
    project: ProjectId,
    is_worktree: bool,
    is_on_this_machine: bool,
}

pub(crate) fn folders_of_projects(workspace: &SavedWorkspace) -> Vec<ProjectFolder> {
    let folder_of = |folder: &Path, project: &ProjectId, is_worktree| ProjectFolder {
        folder: folder.to_path_buf(),
        project: project.clone(),
        is_worktree,
        is_on_this_machine: workspace
            .project(project)
            .is_none_or(|it| it.host.is_none()),
    };
    let worktrees = workspace
        .worktrees
        .iter()
        .map(|worktree| folder_of(worktree.folder(), &worktree.project_id, true));
    let projects = workspace
        .projects
        .iter()
        .map(|project| folder_of(project.folder(), project.id(), false));
    worktrees.chain(projects).collect()
}

/// The project whose folder most closely holds `directory`, a worktree's before its own. Links
/// are followed: a shell's directory is the real one of a folder saved through a link. Blocking.
pub(crate) fn project_holding(folders: &[ProjectFolder], directory: &Path) -> Option<ProjectId> {
    let real_directory = comparable_path(directory);
    let depth_holding = |held: &ProjectFolder| {
        let (folder, inside) = match held.is_on_this_machine {
            true => (comparable_path(&held.folder), real_directory.as_path()),
            false => (held.folder.clone(), directory),
        };
        inside
            .starts_with(&folder)
            .then(|| folder.components().count())
    };
    folders
        .iter()
        .filter_map(|held| Some(((held.is_worktree, depth_holding(held)?), held)))
        .max_by_key(|(closeness, _)| *closeness)
        .map(|(_, held)| held.project.clone())
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::Project;
    use multishell_core::model::worktree::Worktree;

    use super::*;

    #[test]
    fn a_folder_inside_a_linked_worktree_names_that_worktrees_project() {
        let mut workspace = SavedWorkspace::default();
        workspace
            .projects
            .push(Project::new(Path::new("/code/widgets")));
        workspace.worktrees.push(Worktree::new(
            Path::new("/code/widgets-worktrees/feat"),
            ProjectId::new("/code/widgets"),
            "a".to_owned(),
        ));

        assert_eq!(
            project_holding(
                &folders_of_projects(&workspace),
                Path::new("/code/widgets-worktrees/feat/src")
            ),
            Some(ProjectId::new("/code/widgets"))
        );
        assert_eq!(
            project_holding(
                &folders_of_projects(&workspace),
                Path::new("/code/widgets/src")
            ),
            Some(ProjectId::new("/code/widgets"))
        );
        assert_eq!(
            project_holding(&folders_of_projects(&workspace), Path::new("/elsewhere")),
            None
        );
    }

    #[test]
    fn the_inner_of_two_projects_holds_a_folder_named_through_a_long_link_to_the_outer() {
        let scratch = multishell_test_support::scratch::scratch_dir("nested-projects");
        let real = scratch.path().join("real");
        let link = scratch.path().join("a/longer/way/to/link");
        std::fs::create_dir_all(real.join("inner/src")).unwrap();
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let inner = real.join("inner");
        let workspace = SavedWorkspace {
            projects: [&inner, &link].map(|it| Project::new(it)).into(),
            ..SavedWorkspace::default()
        };

        let held_by = project_holding(&folders_of_projects(&workspace), &link.join("inner/src"));

        assert_eq!(held_by, Some(ProjectId::new(&inner)));
    }

    #[test]
    fn a_folder_is_held_by_a_project_or_worktree_saved_through_a_link_to_it() {
        let scratch = multishell_test_support::scratch::scratch_dir("held-through-a-link");
        let real = scratch.path().join("real");
        let link = scratch.path().join("link");
        std::fs::create_dir_all(real.join("widgets/src")).unwrap();
        std::fs::create_dir_all(real.join("feat/src")).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let project = link.join("widgets");
        let mut workspace = SavedWorkspace::default();
        workspace.projects.push(Project::new(&project));
        workspace.worktrees.push(Worktree::new(
            &link.join("feat"),
            ProjectId::new(&project),
            "a".to_owned(),
        ));

        for inside in ["widgets", "widgets/src", "feat/src"] {
            let held_by = project_holding(&folders_of_projects(&workspace), &real.join(inside));
            assert_eq!(
                held_by.as_ref(),
                Some(&ProjectId::new(&project)),
                "{inside}"
            );
        }
        assert_eq!(
            project_holding(&folders_of_projects(&workspace), &real),
            None
        );
    }
}
