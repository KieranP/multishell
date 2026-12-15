//! What a repository's file may name on the reader's disk: only what is under
//! the checkout. See Docs/design/settings.md.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::SharedProjectSettings;
use crate::model::project::Project;
use crate::model::settings::WorktreeSettings;
use crate::on_disk::resolved_components_strictly_under;
use crate::shared::listed_paths::{listed_path_stays_inside, listed_paths};
use crate::trimming::trimmed_spaces;

/// The three keys that put paths on the reader's disk, as confinement left
/// them on the project's host, where the disk it asks is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfinedPaths {
    pub worktree_directory: Option<String>,
    pub linked_paths: Option<String>,
    pub copied_paths: Option<String>,
}

impl SharedProjectSettings {
    /// The three keys held to the checkout, a refused value dropped whole. The
    /// digest is untouched, so a yes still holds.
    pub fn confined(&self, project: &Project, home: Option<&Path>) -> SharedProjectSettings {
        self.with_confined_paths(self.confined_paths(project, home))
    }

    /// What `confined` keeps of the three keys. Asks the disk.
    pub fn confined_paths(&self, project: &Project, home: Option<&Path>) -> ConfinedPaths {
        ConfinedPaths {
            worktree_directory: self
                .worktree_directory
                .clone()
                .filter(|it| holds_worktree_directory(it, project, home)),
            linked_paths: keeping_contained(self.linked_paths.as_deref()),
            copied_paths: keeping_contained(self.copied_paths.as_deref()),
        }
    }

    /// These settings with a host's confinement of the three keys; a key the
    /// file has not got stays absent whatever `paths` says.
    pub fn with_confined_paths(&self, paths: ConfinedPaths) -> SharedProjectSettings {
        SharedProjectSettings {
            worktree_directory: self
                .worktree_directory
                .as_ref()
                .and(paths.worktree_directory),
            linked_paths: self.linked_paths.as_ref().and(paths.linked_paths),
            copied_paths: self.copied_paths.as_ref().and(paths.copied_paths),
            ..self.clone()
        }
    }
}

/// Whether the folder worktrees would go in, links resolved as far as it
/// exists, is strictly under the checkout. Asks the disk.
fn holds_worktree_directory(directory: &str, project: &Project, home: Option<&Path>) -> bool {
    // Unexpanded, `~` would read as a folder of that name in the checkout,
    // where the create, knowing the home, puts it somewhere else.
    let written = trimmed_spaces(directory);
    if home.is_none() && (written == "~" || written.starts_with("~/")) {
        return false;
    }
    let container = WorktreeSettings {
        worktree_directory: directory.to_owned(),
        ..WorktreeSettings::default()
    }
    .worktree_container(&project.name(), project.folder(), home);
    resolved_components_strictly_under(&container, project.folder()).is_some()
}

/// The entries the checkout may name, as one text, `None` where none is left;
/// a list with nothing to drop comes back as written.
fn keeping_contained(list: Option<&str>) -> Option<String> {
    let list = list?;
    let entries = listed_paths(list);
    let kept: Vec<&str> = entries
        .iter()
        .map(String::as_str)
        .filter(|it| listed_path_stays_inside(it))
        .collect();
    if kept.len() == entries.len() {
        return Some(list.to_owned());
    }
    (!kept.is_empty()).then(|| kept.join("\n"))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;

    use multishell_test_support::scratch::{physical_path, scratch_dir};

    use super::*;

    const HOME: &str = "/Users/dev";

    fn project() -> Project {
        Project::new(Path::new("/Users/dev/Work/multishell"))
    }

    fn holds(directory: &str) -> bool {
        holds_worktree_directory(directory, &project(), Some(Path::new(HOME)))
    }

    fn lists(linked: &str, copied: &str) -> SharedProjectSettings {
        SharedProjectSettings {
            linked_paths: Some(linked.to_owned()),
            copied_paths: Some(copied.to_owned()),
            ..SharedProjectSettings::default()
        }
    }

    fn scratch_repository(tag: &str) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let scratch = scratch_dir(tag);
        let root = physical_path(scratch.path()).unwrap();
        let repository = root.join("repo");
        let elsewhere = root.join("elsewhere");
        fs::create_dir_all(&repository).unwrap();
        fs::create_dir_all(&elsewhere).unwrap();
        (scratch, repository, elsewhere)
    }

    #[test]
    fn a_directory_under_the_checkout_stands() {
        for directory in [
            ".worktrees",
            "trees/{project}",
            "  .worktrees  ",
            "~/Work/multishell/.worktrees",
            "/Users/dev/Work/multishell/trees",
            "$HOME/trees",
        ] {
            assert!(holds(directory), "{directory:?}");
        }
    }

    #[test]
    fn every_directory_outside_the_checkout_is_refused() {
        for directory in [
            "~/.claude/skills",
            "~",
            "/tmp/trees",
            "/",
            "../{project}-worktrees",
            "..",
            ".worktrees/../..",
            "",
            "   ",
            ".",
            "./",
            "/Users/dev/Work/multishell",
            "/Users/dev/Work/multishell-worktrees",
        ] {
            assert!(!holds(directory), "{directory:?}");
        }
    }

    #[test]
    fn a_directory_under_a_home_not_known_is_refused() {
        let refused = |directory: &str| !holds_worktree_directory(directory, &project(), None);
        assert!(refused("~/Work/multishell/.worktrees"));
        assert!(refused("~"));
        assert!(
            !refused("~bob/trees"),
            "a folder named ~bob in the checkout"
        );
    }

    #[test]
    fn a_committed_symlink_cannot_carry_the_directory_out_of_the_checkout() {
        let (_scratch, repository, elsewhere) = scratch_repository("confined");
        symlink(&elsewhere, repository.join("trees")).unwrap();
        let project = Project::new(&repository);

        assert!(!holds_worktree_directory("trees", &project, None));
    }

    #[test]
    fn a_committed_symlink_cannot_carry_a_directory_not_yet_made_out_of_the_checkout() {
        let (scratch, repository, elsewhere) = scratch_repository("confined-unmade");
        symlink(&elsewhere, repository.join("wt")).unwrap();
        symlink(scratch.path().join("nowhere"), repository.join("dangling")).unwrap();
        let project = Project::new(&repository);

        assert!(!holds_worktree_directory("wt/new/deeper", &project, None));
        assert!(!holds_worktree_directory("dangling/new", &project, None));
        assert!(holds_worktree_directory("trees/new", &project, None));
    }

    #[test]
    fn a_refused_directory_is_dropped_whole_and_the_rest_of_the_file_stands() {
        let shared = SharedProjectSettings {
            worktree_directory: Some("~/.claude/skills".to_owned()),
            branch_prefix: Some("team/".to_owned()),
            post_create_hook: Some("npm ci".to_owned()),
            digest: Some("beef".to_owned()),
            ..SharedProjectSettings::default()
        };

        let confined = shared.confined(&project(), Some(Path::new(HOME)));

        assert_eq!(
            confined,
            SharedProjectSettings {
                worktree_directory: None,
                ..shared
            }
        );
    }

    #[test]
    fn a_directory_inside_and_lists_with_nothing_to_drop_come_back_as_written() {
        let shared = SharedProjectSettings {
            worktree_directory: Some(" .worktrees ".to_owned()),
            ..lists("node_modules\n# the cache\nnode_modules\n", "  .env  ")
        };

        assert_eq!(shared.confined(&project(), Some(Path::new(HOME))), shared);
    }

    #[test]
    fn a_refused_list_entry_is_dropped_and_the_rest_of_its_list_kept() {
        let confined = lists(
            "node_modules\n~/.ssh/id_ed25519\n.cache",
            "../secrets\n.env",
        )
        .confined(&project(), Some(Path::new(HOME)));

        assert_eq!(
            confined.linked_paths.as_deref(),
            Some("node_modules\n.cache")
        );
        assert_eq!(confined.copied_paths.as_deref(), Some(".env"));
    }

    #[test]
    fn a_hosts_paths_never_add_a_key_the_file_has_not_got() {
        let file = lists("node_modules", ".env");
        let paths = ConfinedPaths {
            worktree_directory: Some("/anywhere".to_owned()),
            linked_paths: None,
            copied_paths: Some(".env".to_owned()),
        };

        let confined = file.with_confined_paths(paths);

        assert_eq!(confined.worktree_directory, None);
        assert_eq!(confined.linked_paths, None);
        assert_eq!(confined.copied_paths.as_deref(), Some(".env"));
    }

    #[test]
    fn a_list_whose_every_entry_is_refused_is_absent() {
        let confined = lists("/etc/passwd\n$HOME/.aws.json", "..\n# only a comment left")
            .confined(&project(), Some(Path::new(HOME)));

        assert_eq!(confined.linked_paths, None);
        assert_eq!(confined.copied_paths, None);
    }
}
