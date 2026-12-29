use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::shared::decoding::present_or_default;
use crate::shared::path_id::path_as_id;
use crate::trimming::{trimmed_or_none, trimmed_spaces};

const DEFAULT_WORKTREE_DIRECTORY: &str = "../{project}-worktrees";
const PROJECT_TOKEN: &str = "{project}";

/// Where worktrees go and how their branches are named, global or a project's in effect.
/// Path and branch decisions read this, never a project's overrides directly.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeSettings {
    /// The folder that holds a project's worktrees, absolute or relative to
    /// the repository root; `~` and `{project}` are expanded.
    #[serde(
        default = "default_worktree_directory",
        deserialize_with = "directory_or_default"
    )]
    pub worktree_directory: String,
    /// Put before branch names typed in the new-worktree sheet.
    #[serde(default, deserialize_with = "present_or_default")]
    pub branch_prefix: String,
}

impl Default for WorktreeSettings {
    fn default() -> WorktreeSettings {
        WorktreeSettings {
            worktree_directory: default_worktree_directory(),
            branch_prefix: String::new(),
        }
    }
}

fn default_worktree_directory() -> String {
    DEFAULT_WORKTREE_DIRECTORY.to_owned()
}

fn directory_or_default<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_else(default_worktree_directory))
}

impl WorktreeSettings {
    /// As creation applies them: a space typed into a field would otherwise
    /// reach the branch name or path.
    pub fn trimmed(&self) -> WorktreeSettings {
        WorktreeSettings {
            worktree_directory: trimmed_spaces(&self.worktree_directory).to_owned(),
            branch_prefix: trimmed_spaces(&self.branch_prefix).to_owned(),
        }
    }

    /// `name` trimmed and given the prefix, unless it already starts with it.
    pub fn qualified_branch(&self, name: &str) -> String {
        let prefix = &self.branch_prefix;
        let trimmed = trimmed_spaces(name);
        // By byte: a separator ending the prefix joins a combining mark after
        // it into one grapheme.
        if prefix.is_empty() || trimmed.as_bytes().starts_with(prefix.as_bytes()) {
            trimmed.to_owned()
        } else {
            format!("{prefix}{trimmed}")
        }
    }

    /// The folder new worktrees are made in. Blank is the default: an empty path resolves to
    /// the repository itself, putting worktrees in the main checkout as untracked files.
    pub fn worktree_container(
        &self,
        project_name: &str,
        project_folder: &Path,
        home: Option<&Path>,
    ) -> PathBuf {
        let written =
            trimmed_or_none(&self.worktree_directory).unwrap_or(DEFAULT_WORKTREE_DIRECTORY);
        let expanded = expanding_tilde(&written.replace(PROJECT_TOKEN, project_name), home);
        path_as_id(&project_folder.join(expanded))
    }

    /// Where a branch's worktree goes: the container and a slug, always
    /// strictly inside it, the path being shown before git is asked.
    pub fn worktree_path(
        &self,
        branch: &str,
        project_name: &str,
        project_folder: &Path,
        home: Option<&Path>,
    ) -> PathBuf {
        // By char: a slash before a combining mark is one grapheme a
        // grapheme search would miss.
        let mut slug: String = branch
            .chars()
            .map(|it| if it == '/' || it == ' ' { '-' } else { it })
            .collect();
        if slug.is_empty() || slug == "." || slug == ".." {
            slug = "_".to_owned();
        }
        self.worktree_container(project_name, project_folder, home)
            .join(slug)
    }
}

/// `home` is the project's host's, not always this machine's.
fn expanding_tilde(path: &str, home: Option<&Path>) -> PathBuf {
    match (path_under_home(path), home) {
        (Some(""), Some(home)) => home.to_owned(),
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(path),
    }
}

/// What follows `~` or `~/`, `None` for a path named any other way: a shell
/// would also take `~name` to that user's home.
pub(super) fn path_under_home(path: &str) -> Option<&str> {
    let rest = path.strip_prefix('~')?;
    (rest.is_empty() || rest.starts_with('/')).then(|| rest.trim_start_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROJECT: &str = "multishell";

    fn folder() -> &'static Path {
        Path::new("/Users/dev/Work/multishell")
    }

    fn container(directory: &str) -> PathBuf {
        WorktreeSettings {
            worktree_directory: directory.to_owned(),
            ..WorktreeSettings::default()
        }
        .worktree_container(PROJECT, folder(), None)
    }

    fn checkout(branch: &str) -> PathBuf {
        WorktreeSettings::default().worktree_path(branch, PROJECT, folder(), None)
    }

    #[test]
    fn an_empty_object_reads_as_the_default_worktree_settings() {
        let settings: WorktreeSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings, WorktreeSettings::default());
        let nulls: WorktreeSettings =
            serde_json::from_str(r#"{ "worktreeDirectory": null, "branchPrefix": null }"#).unwrap();
        assert_eq!(nulls, WorktreeSettings::default());
        assert!(serde_json::from_str::<WorktreeSettings>(r#"{ "branchPrefix": 3 }"#).is_err());
    }

    #[test]
    fn the_settings_are_written_under_the_keys_the_state_file_has() {
        assert_eq!(
            serde_json::to_value(WorktreeSettings::default()).unwrap(),
            serde_json::json!({ "worktreeDirectory": "../{project}-worktrees", "branchPrefix": "" })
        );
    }

    #[test]
    fn the_branch_prefix_is_applied_once() {
        let settings = WorktreeSettings {
            branch_prefix: "kieran/".to_owned(),
            ..WorktreeSettings::default()
        };
        assert_eq!(settings.qualified_branch("tabs"), "kieran/tabs");
        assert_eq!(settings.qualified_branch("kieran/tabs"), "kieran/tabs");
    }

    #[test]
    fn a_typed_prefix_followed_by_a_combining_mark_is_not_added_again() {
        let settings = WorktreeSettings {
            branch_prefix: "kp/".to_owned(),
            ..WorktreeSettings::default()
        };
        assert_eq!(
            settings.qualified_branch("kp/\u{0301}foo"),
            "kp/\u{0301}foo"
        );
    }

    #[test]
    fn an_empty_prefix_leaves_the_name_alone_but_trimmed() {
        assert_eq!(
            WorktreeSettings::default().qualified_branch(" tabs "),
            "tabs"
        );
    }

    #[test]
    fn trimming_takes_spaces_off_both_fields() {
        let settings = WorktreeSettings {
            worktree_directory: " /a ".to_owned(),
            branch_prefix: "\tkp/ ".to_owned(),
        };
        assert_eq!(
            settings.trimmed(),
            WorktreeSettings {
                worktree_directory: "/a".to_owned(),
                branch_prefix: "kp/".to_owned(),
            }
        );
    }

    #[test]
    fn the_default_container_is_a_sibling_named_after_the_project() {
        assert_eq!(
            WorktreeSettings::default().worktree_container(PROJECT, folder(), None),
            Path::new("/Users/dev/Work/multishell-worktrees")
        );
    }

    #[test]
    fn an_absolute_container_ignores_the_repository_path() {
        assert_eq!(container("/tmp/trees"), Path::new("/tmp/trees"));
    }

    #[test]
    fn a_relative_container_resolves_against_the_repository() {
        assert_eq!(
            container(".worktrees"),
            Path::new("/Users/dev/Work/multishell/.worktrees")
        );
    }

    #[test]
    fn a_blank_container_means_the_default_not_the_repository() {
        for text in ["", " ", "\t"] {
            assert_eq!(
                container(text),
                Path::new("/Users/dev/Work/multishell-worktrees"),
                "{text:?}"
            );
        }
    }

    #[test]
    fn slashes_in_branch_names_become_one_directory() {
        assert_eq!(
            checkout("feat/tabs"),
            Path::new("/Users/dev/Work/multishell-worktrees/feat-tabs")
        );
    }

    #[test]
    fn a_slash_before_a_combining_mark_still_becomes_a_dash() {
        let path = checkout("feature/\u{0301}x");
        assert_eq!(path.file_name().unwrap(), "feature-\u{0301}x");
    }

    #[test]
    fn no_branch_name_can_put_a_worktree_outside_the_container() {
        let container = WorktreeSettings::default().worktree_container(PROJECT, folder(), None);
        for name in [
            "..",
            ".",
            "",
            " ",
            "../..",
            "/",
            "//",
            "a/../../b",
            "...",
            "./x",
            "-",
        ] {
            let path = path_as_id(&checkout(name));
            assert_eq!(
                path.parent(),
                Some(container.as_path()),
                "{name} -> {path:?}"
            );
            assert!(path.file_name().is_some_and(|it| !it.is_empty()), "{name}");
        }
    }

    #[test]
    fn tilde_expands_to_the_home_directory_it_is_given() {
        let home = Path::new("/home/dev");
        let settings = |directory: &str| WorktreeSettings {
            worktree_directory: directory.to_owned(),
            ..WorktreeSettings::default()
        };
        let repo = Path::new("/w/repo");
        assert_eq!(
            settings("~/trees").worktree_container("repo", repo, Some(home)),
            path_as_id(&home.join("trees"))
        );
        assert_eq!(
            settings("~").worktree_container("repo", repo, Some(home)),
            path_as_id(home)
        );
        assert_eq!(
            settings("~//trees").worktree_container("repo", repo, Some(home)),
            path_as_id(&home.join("trees"))
        );
    }

    #[test]
    fn the_project_placeholder_is_filled_in_an_absolute_directory_too() {
        let settings = WorktreeSettings {
            worktree_directory: "/srv/trees/{project}".to_owned(),
            ..WorktreeSettings::default()
        };
        assert_eq!(
            settings.worktree_container("repo", Path::new("/w/repo"), None),
            Path::new("/srv/trees/repo")
        );
    }

    #[test]
    fn a_tilde_in_the_middle_or_naming_a_user_is_not_expanded() {
        let settings = |directory: &str| WorktreeSettings {
            worktree_directory: directory.to_owned(),
            ..WorktreeSettings::default()
        };
        let repo = Path::new("/w/repo");
        assert_eq!(
            settings("odd~name").worktree_container("repo", repo, None),
            Path::new("/w/repo/odd~name")
        );
        assert_eq!(
            settings("~bob/trees").worktree_container("repo", repo, None),
            Path::new("/w/repo/~bob/trees")
        );
    }
}
