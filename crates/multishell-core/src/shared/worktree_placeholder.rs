//! What an agent's flags or custom command may stand in for, written
//! `{{branch}}`; see Docs/design/agents/launch-arguments.md. An editor line
//! has only `{path}`.

use crate::model::project::Project;
use crate::model::worktree::Worktree;

/// One placeholder, whose name inside the braces never changes: users have
/// typed it into settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WorktreePlaceholder {
    /// The branch, or the short SHA when detached.
    Branch,
    /// The first port of the worktree's block, with no value where it has none.
    Port,
    /// The repository's folder name.
    ProjectName,
    /// The repository root.
    ProjectPath,
    /// What the sidebar calls the worktree: the user's name for it, else its
    /// branch.
    WorktreeName,
    /// The worktree's directory.
    WorktreePath,
}

impl WorktreePlaceholder {
    pub const ALL: [Self; 6] = [
        Self::Branch,
        Self::Port,
        Self::ProjectName,
        Self::ProjectPath,
        Self::WorktreeName,
        Self::WorktreePath,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Branch => "branch",
            Self::Port => "port",
            Self::ProjectName => "project",
            Self::ProjectPath => "project_path",
            Self::WorktreeName => "worktree",
            Self::WorktreePath => "worktree_path",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|it| it.name() == name)
    }

    /// As typed into a line: `{{branch}}`.
    pub fn token(self) -> String {
        format!("{{{{{}}}}}", self.name())
    }

    /// What a custom command or an action reads the value from, and the hook
    /// variable meaning the same.
    pub fn variable(self) -> &'static str {
        match self {
            Self::Branch => "MULTISHELL_BRANCH",
            Self::Port => "MULTISHELL_PORT",
            Self::ProjectName => "MULTISHELL_PROJECT_NAME",
            Self::ProjectPath => "MULTISHELL_PROJECT_PATH",
            Self::WorktreeName => "MULTISHELL_WORKTREE_NAME",
            Self::WorktreePath => "MULTISHELL_WORKTREE_PATH",
        }
    }
}

/// Each placeholder's value for one worktree. The worktree's name and port
/// are what the workspace says, which the worktree record cannot answer alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaceholderValues {
    /// The short SHA on a detached worktree, never blank: an empty value
    /// reads as an error the agent reports, where a wrong name does not.
    pub branch: String,
    pub port: Option<u16>,
    pub project_name: String,
    pub project_path: String,
    pub worktree_name: String,
    pub worktree_path: String,
}

impl PlaceholderValues {
    /// `worktree_name` and `port` are the workspace's, which the records alone
    /// cannot answer.
    pub fn of(
        project: &Project,
        worktree: &Worktree,
        worktree_name: String,
        port: Option<u16>,
    ) -> PlaceholderValues {
        PlaceholderValues {
            branch: worktree.branch.clone().unwrap_or_else(|| worktree.name()),
            port,
            project_name: project.name(),
            project_path: project.folder().display().to_string(),
            worktree_name,
            worktree_path: worktree.folder().display().to_string(),
        }
    }

    pub fn value(&self, placeholder: WorktreePlaceholder) -> Option<String> {
        let text = match placeholder {
            WorktreePlaceholder::Branch => &self.branch,
            WorktreePlaceholder::Port => return self.port.map(|it| it.to_string()),
            WorktreePlaceholder::ProjectName => &self.project_name,
            WorktreePlaceholder::ProjectPath => &self.project_path,
            WorktreePlaceholder::WorktreeName => &self.worktree_name,
            WorktreePlaceholder::WorktreePath => &self.worktree_path,
        };
        Some(text.clone())
    }

    /// Each placeholder that has a value, beside it.
    pub fn entries(&self) -> impl Iterator<Item = (WorktreePlaceholder, String)> + '_ {
        WorktreePlaceholder::ALL
            .into_iter()
            .filter_map(|it| self.value(it).map(|value| (it, value)))
    }

    /// One pass over what was typed, so a token inside a value is text; an
    /// unknown placeholder, or one with no value, is left as typed.
    pub fn expand(&self, text: &str) -> String {
        let mut result = String::new();
        let mut rest = text;
        while let Some(open) = rest.find("{{")
            && let Some(close) = rest[open + 2..].find("}}").map(|it| it + open + 2)
        {
            result.push_str(&rest[..open]);
            let value =
                WorktreePlaceholder::named(&rest[open + 2..close]).and_then(|it| self.value(it));
            match value {
                Some(value) => result.push_str(&value),
                None => result.push_str(&rest[open..close + 2]),
            }
            rest = &rest[close + 2..];
        }
        result + rest
    }
}

#[cfg(test)]
pub(crate) mod sample {
    use super::PlaceholderValues;

    /// A worktree of `/Users/dev/Work/multishell` on `kieran/fix`, which the
    /// sidebar calls "The fix", its block starting at 3040.
    pub(crate) fn values() -> PlaceholderValues {
        PlaceholderValues {
            worktree_name: "The fix".to_owned(),
            ..values_on_branch("kieran/fix")
        }
    }

    /// A worktree on `branch`, named for it.
    pub(crate) fn values_on_branch(branch: &str) -> PlaceholderValues {
        PlaceholderValues {
            branch: branch.to_owned(),
            port: Some(3040),
            project_name: "multishell".to_owned(),
            project_path: "/Users/dev/Work/multishell".to_owned(),
            worktree_name: branch.to_owned(),
            worktree_path: "/Users/dev/Work/multishell-worktrees/fix".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_placeholder_has_a_value_where_the_worktree_has_a_port() {
        let values: Vec<(WorktreePlaceholder, String)> = sample::values().entries().collect();
        assert_eq!(values.len(), WorktreePlaceholder::ALL.len());
        assert_eq!(
            sample::values().value(WorktreePlaceholder::Port).as_deref(),
            Some("3040")
        );
        let unported = PlaceholderValues {
            port: None,
            ..sample::values()
        };
        assert_eq!(
            unported.entries().count(),
            WorktreePlaceholder::ALL.len() - 1
        );
    }

    #[test]
    fn a_placeholder_is_named_and_read_as_the_settings_and_hooks_spell_it() {
        for placeholder in WorktreePlaceholder::ALL {
            assert_eq!(
                WorktreePlaceholder::named(placeholder.name()),
                Some(placeholder)
            );
        }
        assert_eq!(WorktreePlaceholder::ProjectPath.token(), "{{project_path}}");
        assert_eq!(
            WorktreePlaceholder::WorktreeName.variable(),
            "MULTISHELL_WORKTREE_NAME"
        );
        assert_eq!(WorktreePlaceholder::named("nonsense"), None);
    }

    #[test]
    fn a_line_has_its_placeholders_filled_in_and_an_unknown_one_left_as_typed() {
        let values = sample::values();
        assert_eq!(
            values.expand("--name={{branch}}-{{worktree}} {{nonsense}} {{"),
            "--name=kieran/fix-The fix {{nonsense}} {{"
        );
        assert_eq!(values.expand("{{{branch}}}"), "{{{branch}}}");
    }

    #[test]
    fn a_value_holding_a_placeholder_is_not_expanded_again() {
        let values = PlaceholderValues {
            branch: "feat/{{project}}".to_owned(),
            worktree_name: "{{project_path}}".to_owned(),
            ..sample::values()
        };
        assert_eq!(
            values.expand("--name={{branch}}"),
            "--name=feat/{{project}}"
        );
        assert_eq!(values.expand("--w={{worktree}}"), "--w={{project_path}}");
    }

    #[test]
    fn a_detached_worktree_stands_for_its_branch_by_its_short_sha() {
        let project = Project::new(std::path::Path::new("/code/widgets"));
        let mut worktree = Worktree::new(
            std::path::Path::new("/code/widgets-worktrees/fix"),
            project.id().clone(),
            "abc1234def".to_owned(),
        );
        let detached = PlaceholderValues::of(&project, &worktree, "fix".to_owned(), None);
        worktree.branch = Some("kieran/fix".to_owned());
        let on_branch =
            PlaceholderValues::of(&project, &worktree, "The fix".to_owned(), Some(3040));

        assert_eq!(detached.branch, "abc1234");
        assert_eq!(on_branch.branch, "kieran/fix");
        assert_eq!(on_branch.project_name, "widgets");
        assert_eq!(on_branch.worktree_path, "/code/widgets-worktrees/fix");
        assert_eq!(on_branch.expand("{{worktree}}:{{port}}"), "The fix:3040");
    }

    #[test]
    fn a_worktree_without_a_port_block_leaves_the_port_token_as_typed() {
        let values = PlaceholderValues {
            port: None,
            ..sample::values()
        };
        assert_eq!(values.expand("--port={{port}}"), "--port={{port}}");
    }
}
