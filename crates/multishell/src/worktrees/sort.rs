//! The order a project's worktree rows are drawn in. The main worktree and
//! the trunk keep the top whatever the sort says; see worktrees/sidebar.md.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::time::SystemTime;

use gpui::App;
use multishell_core::model::project::Project;
use multishell_core::model::settings::{RowSettings, WorktreeSortOrder};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::{Worktree, WorktreeId};

use multishell_git::USUAL_DEFAULT_BRANCHES;

use crate::finder_order::finder_order;
use crate::git_state;
use crate::shared_settings::row_settings_in_force;
use crate::time_order::{newest_first, oldest_first};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
    Primary,
    Trunk,
    Active,
    Other,
}

struct SortRule<'a> {
    order: WorktreeSortOrder,
    shows_active_first: bool,
    /// The default branch git's scan resolved, else main and master count.
    trunk: Option<&'a str>,
}

/// One worktree with what the sort reads of it.
struct SortKey<'a> {
    worktree: &'a Worktree,
    name: String,
    is_active: bool,
    /// Its branch's last commit, `None` until the branch scan reads it.
    last_commit: Option<SystemTime>,
}

/// `listed`, all of `project`'s, in the order the sidebar draws their rows.
pub(crate) fn in_drawn_order<'a>(
    workspace: &SavedWorkspace,
    project: &Project,
    listed: &[&'a Worktree],
    active: &BTreeSet<WorktreeId>,
    cx: &App,
) -> Vec<&'a Worktree> {
    sorted_worktrees(
        workspace,
        row_settings_in_force(project, cx),
        listed,
        active,
        git_state::trunk_of(project.id(), cx),
        |worktree| git_state::last_commit_time_of(worktree, cx),
    )
}

/// `worktrees`, all of one project's, in the order its settings in force say.
pub(super) fn sorted_worktrees<'a>(
    workspace: &SavedWorkspace,
    settings: RowSettings<'_>,
    worktrees: &[&'a Worktree],
    active: &BTreeSet<WorktreeId>,
    trunk: Option<&str>,
    last_commit: impl Fn(&Worktree) -> Option<SystemTime>,
) -> Vec<&'a Worktree> {
    let rule = SortRule {
        order: settings
            .worktree_sort_order
            .unwrap_or(workspace.worktree_sort_order),
        shows_active_first: settings
            .shows_active_worktrees_first
            .unwrap_or(workspace.shows_active_worktrees_first),
        trunk,
    };
    let keys = worktrees
        .iter()
        .map(|&worktree| SortKey {
            worktree,
            name: workspace.display_name_of(worktree),
            is_active: active.contains(worktree.id()),
            last_commit: last_commit(worktree),
        })
        .collect();
    rule.sorted(keys)
}

impl SortRule<'_> {
    /// Total and stable: every comparison falls through to the path. The
    /// last-commit orders sort by name until the branch dates are read.
    fn sorted<'w>(&self, mut keys: Vec<SortKey<'w>>) -> Vec<&'w Worktree> {
        keys.sort_by(|a, b| self.ordering(a, b));
        keys.into_iter().map(|key| key.worktree).collect()
    }

    fn tier(&self, key: &SortKey<'_>) -> Tier {
        let worktree = key.worktree;
        if worktree.is_primary {
            return Tier::Primary;
        }
        if is_trunk(worktree.branch.as_deref(), self.trunk) {
            Tier::Trunk
        } else if self.shows_active_first && key.is_active {
            Tier::Active
        } else {
            Tier::Other
        }
    }

    fn ordering(&self, a: &SortKey<'_>, b: &SortKey<'_>) -> Ordering {
        let created = |key: &SortKey<'_>| key.worktree.created_at;
        self.tier(a)
            .cmp(&self.tier(b))
            .then_with(|| match self.order {
                WorktreeSortOrder::Alphabetical => Ordering::Equal,
                WorktreeSortOrder::CreatedNewestFirst => newest_first(created(a), created(b)),
                WorktreeSortOrder::CreatedOldestFirst => oldest_first(created(a), created(b)),
                WorktreeSortOrder::CommittedNewestFirst => {
                    newest_first(a.last_commit, b.last_commit)
                }
                WorktreeSortOrder::CommittedOldestFirst => {
                    oldest_first(a.last_commit, b.last_commit)
                }
            })
            .then_with(|| finder_order(&a.name, &b.name))
            .then_with(|| a.worktree.id().cmp(b.worktree.id()))
    }
}

/// The project's default branch as git's scan resolved it, else main or
/// master; never deleted with its worktree.
pub(super) fn is_trunk(branch: Option<&str>, trunk: Option<&str>) -> bool {
    branch.is_some_and(|branch| match trunk {
        Some(trunk) => branch == trunk,
        None => USUAL_DEFAULT_BRANCHES.contains(&branch),
    })
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::ProjectId;
    use multishell_core::model::worktree::WorktreeId;
    use std::collections::BTreeSet;
    use std::path::Path;
    use std::time::Duration;

    use multishell_core::model::settings::ProjectSettings;
    use multishell_core::model::workspace::SavedWorkspace;

    use super::*;

    fn worktree(name: &str, seconds: Option<u64>) -> Worktree {
        let mut worktree = Worktree::new(
            &Path::new("/repos").join(name),
            ProjectId::new("/repos/widgets"),
            "a".to_owned(),
        );
        worktree.branch = Some(name.to_owned());
        worktree.created_at = seconds.map(|it| SystemTime::UNIX_EPOCH + Duration::from_secs(it));
        worktree
    }

    fn names(rule: &SortRule<'_>, worktrees: &[Worktree], active: &[&str]) -> Vec<String> {
        let keys = worktrees
            .iter()
            .map(|worktree| SortKey {
                worktree,
                name: worktree.name(),
                is_active: active.contains(&worktree.name().as_str()),
                last_commit: worktree.created_at,
            })
            .collect();
        rule.sorted(keys).into_iter().map(Worktree::name).collect()
    }

    #[test]
    fn the_main_worktree_then_the_trunk_lead_and_the_rest_go_by_name_as_finder_orders() {
        let mut primary = worktree("widgets", None);
        primary.is_primary = true;
        let worktrees = [
            worktree("feat-10", None),
            worktree("Feat-2", None),
            worktree("main", None),
            primary,
        ];
        let rule = SortRule {
            order: WorktreeSortOrder::Alphabetical,
            shows_active_first: false,
            trunk: None,
        };
        assert_eq!(
            names(&rule, &worktrees, &[]),
            ["widgets", "main", "Feat-2", "feat-10"]
        );
    }

    #[test]
    fn the_newest_first_order_puts_undated_worktrees_last() {
        let worktrees = [
            worktree("old", Some(10)),
            worktree("undated", None),
            worktree("new", Some(20)),
        ];
        let rule = SortRule {
            order: WorktreeSortOrder::CreatedNewestFirst,
            shows_active_first: false,
            trunk: None,
        };
        assert_eq!(names(&rule, &worktrees, &[]), ["new", "old", "undated"]);
    }

    #[test]
    fn the_last_commit_orders_go_by_the_branch_date_and_put_undated_worktrees_last() {
        let mut worktrees = [
            worktree("alpha", Some(20)),
            worktree("beta", Some(10)),
            worktree("undated", None),
        ];
        let rule = |order| SortRule {
            order,
            shows_active_first: false,
            trunk: None,
        };
        assert_eq!(
            names(
                &rule(WorktreeSortOrder::CommittedOldestFirst),
                &worktrees,
                &[]
            ),
            ["beta", "alpha", "undated"]
        );
        worktrees[1].created_at = Some(SystemTime::UNIX_EPOCH + Duration::from_secs(30));
        assert_eq!(
            names(
                &rule(WorktreeSortOrder::CommittedNewestFirst),
                &worktrees,
                &[]
            ),
            ["beta", "alpha", "undated"]
        );
    }

    #[test]
    fn active_worktrees_come_first_only_where_the_setting_says_and_a_set_trunk_replaces_main() {
        let worktrees = [
            worktree("alpha", None),
            worktree("main", None),
            worktree("trunk", None),
            worktree("zed", None),
        ];
        let rule = SortRule {
            order: WorktreeSortOrder::Alphabetical,
            shows_active_first: true,
            trunk: Some("trunk"),
        };
        assert_eq!(
            names(&rule, &worktrees, &["zed"]),
            ["trunk", "zed", "alpha", "main"]
        );
    }

    #[test]
    fn a_projects_own_order_and_active_first_stand_over_the_global_ones() {
        let workspace = SavedWorkspace {
            worktrees: vec![
                worktree("alpha", Some(10)),
                worktree("beta", Some(20)),
                worktree("gamma", Some(30)),
            ],
            worktree_sort_order: WorktreeSortOrder::Alphabetical,
            shows_active_worktrees_first: true,
            ..SavedWorkspace::default()
        };
        let listed: Vec<&Worktree> = workspace.worktrees.iter().collect();
        let active = BTreeSet::from([WorktreeId::new("/repos/beta")]);
        let shown = |settings: &ProjectSettings| -> Vec<String> {
            let settings = settings.row_settings(None);
            sorted_worktrees(&workspace, settings, &listed, &active, None, |_| None)
                .into_iter()
                .map(Worktree::name)
                .collect()
        };
        let mut own = ProjectSettings::default();
        assert_eq!(shown(&own), ["beta", "alpha", "gamma"]);

        own.worktree_sort_order = Some(WorktreeSortOrder::CreatedNewestFirst);
        own.shows_active_worktrees_first = Some(false);

        assert_eq!(shown(&own), ["gamma", "beta", "alpha"]);
    }
}
