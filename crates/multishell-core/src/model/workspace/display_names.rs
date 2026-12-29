//! What the window calls a worktree and a tab.

use super::SavedWorkspace;
use crate::model::tabs::FileTab;
use crate::model::worktree::{Worktree, WorktreeId};
use crate::shared::text::slash_separated_parts;

impl SavedWorkspace {
    /// The user's name for its row, where they gave one.
    pub fn custom_name_of(&self, worktree: &WorktreeId) -> Option<&str> {
        self.custom_worktree_names.get(worktree).map(String::as_str)
    }

    /// The user's name for its row, else its branch.
    pub fn display_name_of(&self, worktree: &Worktree) -> String {
        self.custom_name_of(worktree.id())
            .map_or_else(|| worktree.name(), str::to_owned)
    }

    /// The file's name, lengthened to the shortest trailing path that tells it
    /// from every other open file of that name in the worktree: `lib/user.rb`.
    pub fn file_tab_title(&self, tab: &FileTab) -> String {
        let others_in_worktree: Vec<&str> = self
            .file_tabs
            .iter()
            .filter(|other| other.id != tab.id && other.worktree_id == tab.worktree_id)
            .map(|other| other.path.as_str())
            .collect();
        shortest_telling_suffix(&tab.path, &others_in_worktree)
    }
}

fn shortest_telling_suffix(path: &str, others: &[&str]) -> String {
    let parts = slash_separated_parts(path);
    let others: Vec<Vec<&str>> = others
        .iter()
        .map(|other| slash_separated_parts(other))
        .collect();
    let tail = |length: usize| {
        parts
            .get(parts.len().saturating_sub(length)..)
            .unwrap_or_default()
    };
    let mut length = 1;
    while length < parts.len() && others.iter().any(|other| other.ends_with(tail(length))) {
        length += 1;
    }
    tail(length).join("/")
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::model::project::ProjectId;
    use crate::model::tabs::GroupId;

    #[test]
    fn a_worktree_is_called_by_the_users_name_for_it_else_by_its_branch() {
        let mut worktree = Worktree::new(
            Path::new("/repo-fix"),
            ProjectId::new("/repo"),
            "abc1234def".to_owned(),
        );
        worktree.branch = Some("fix/parser-crash".to_owned());
        let mut workspace = SavedWorkspace::default();
        assert_eq!(workspace.custom_name_of(worktree.id()), None);
        assert_eq!(workspace.display_name_of(&worktree), "fix/parser-crash");

        workspace
            .custom_worktree_names
            .insert(worktree.id().clone(), "Parser".to_owned());
        assert_eq!(workspace.custom_name_of(worktree.id()), Some("Parser"));
        assert_eq!(workspace.display_name_of(&worktree), "Parser");
    }

    #[test]
    fn a_file_title_is_its_name_lengthened_only_as_far_as_tells_it_from_its_namesakes() {
        assert_eq!(
            shortest_telling_suffix("lib/user.rb", &["app/post.rb"]),
            "user.rb"
        );
        assert_eq!(
            shortest_telling_suffix("lib/user.rb", &["app/user.rb"]),
            "lib/user.rb"
        );
        assert_eq!(
            shortest_telling_suffix("a/lib/user.rb", &["b/lib/user.rb", "lib/user.rb"]),
            "a/lib/user.rb"
        );
        assert_eq!(
            shortest_telling_suffix("user.rb", &["lib/user.rb"]),
            "user.rb"
        );
    }

    #[test]
    fn only_a_namesake_open_in_the_same_worktree_lengthens_a_file_tab_title() {
        let mut workspace = SavedWorkspace::default();
        let group = GroupId::new();
        let tab = |worktree: &str, path: &str| {
            FileTab::new(WorktreeId::new(worktree), group, path.into())
        };
        let user = tab("/repo", "lib/user.rb");
        workspace.file_tabs = vec![user.clone(), tab("/repo-fix", "app/user.rb")];
        assert_eq!(workspace.file_tab_title(&user), "user.rb");

        workspace.file_tabs.push(tab("/repo", "app/user.rb"));
        assert_eq!(workspace.file_tab_title(&user), "lib/user.rb");
    }
}
