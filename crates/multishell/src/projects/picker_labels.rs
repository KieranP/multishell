//! What a picker of projects calls each one.

use std::collections::HashMap;
use std::path::Path;

use multishell_core::model::project::{Project, ProjectId};

use crate::abbreviated_path::{abbreviated_path, local_home_for};

/// A name, with its folder where another project shares it. `home` is this machine's, so a remote folder is shown whole.
pub(crate) fn project_picker_labels(
    projects: &[Project],
    home: Option<&Path>,
) -> HashMap<ProjectId, String> {
    let mut named: HashMap<String, usize> = HashMap::new();
    for project in projects {
        *named.entry(project.name()).or_default() += 1;
    }
    projects
        .iter()
        .map(|project| {
            let name = project.name();
            let label = match named.get(&name) {
                Some(1) => name,
                _ => {
                    let home = local_home_for(project, home);
                    format!("{name}  ({})", abbreviated_path(project.folder(), home))
                }
            };
            (project.id().clone(), label)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_named_projects_are_told_apart_in_the_picker_by_their_folders() {
        let mut remote = Project::new(Path::new("/Users/me/b/widgets"));
        remote.host = Some("box".into());
        let projects = [
            Project::new(Path::new("/Users/me/a/widgets")),
            remote,
            Project::new(Path::new("/Users/me/site")),
        ];

        let labels = project_picker_labels(&projects, Some(Path::new("/Users/me")));

        assert_eq!(labels[projects[0].id()], "widgets  (~/a/widgets)");
        assert_eq!(labels[projects[1].id()], "widgets  (/Users/me/b/widgets)");
        assert_eq!(labels[projects[2].id()], "site");
    }
}
