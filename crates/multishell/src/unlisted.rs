//! What modules keep of a pane, a worktree or a project goes once the store no longer lists it, so
//! one made again at the same path starts with nothing.

use std::collections::HashSet;

use gpui::{App, Global};
use multishell_core::shared::id::PaneId;

use crate::agents;
use crate::git_state;
use crate::handoff::handoff_state::forget_handoffs_but;
use crate::quick_switcher::forget_recent_worktrees_but;
use crate::services;
use crate::shared_settings;
use crate::workspace_state::saved_workspace;
use crate::worktrees::{forget_auto_renames_but, forget_base_updates_but};

/// Taking a global to write wakes all that watches it, so it is taken only where `is_any_gone`.
pub(crate) fn forget_gone<G: Global>(
    is_any_gone: impl FnOnce(&G) -> bool,
    forget: impl FnOnce(&mut G),
    cx: &mut App,
) {
    if cx.try_global::<G>().is_some_and(is_any_gone) {
        forget(cx.global_mut::<G>());
    }
}

pub(crate) fn forget_unlisted(cx: &mut App) {
    let Some(workspace) = saved_workspace(cx) else {
        return;
    };
    let panes: HashSet<PaneId> = workspace.sessions.iter().map(|it| it.id).collect();
    let worktrees = workspace.worktree_ids();
    let projects = workspace.project_ids();
    agents::forget_panes_but(|pane| panes.contains(&pane), cx);
    agents::forget_worktrees_but(|worktree| worktrees.contains(worktree), cx);
    forget_auto_renames_but(|worktree| worktrees.contains(worktree), cx);
    forget_base_updates_but(|worktree| worktrees.contains(worktree), cx);
    forget_handoffs_but(|worktree| worktrees.contains(worktree), cx);
    forget_recent_worktrees_but(|worktree| worktrees.contains(worktree), cx);
    git_state::forget_worktrees_but(|worktree| worktrees.contains(worktree), cx);
    services::forget_pages_but(|worktree| worktrees.contains(worktree), cx);
    git_state::forget_projects_but(|project| projects.contains(project), cx);
    services::forget_projects_but(|project| projects.contains(project), cx);
    shared_settings::forget_projects_but(|project| projects.contains(project), cx);
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Global, TestAppContext};
    use multishell_core::model::project::ProjectId;
    use multishell_core::model::worktree::WorktreeId;
    use multishell_git::WorktreeStatus;
    use multishell_services::ProjectServices;

    use super::*;
    use crate::git_state::{GitState, hear_status_for_test};
    use crate::services::Services;
    use crate::workspace::tests::store_with_one_project;
    use crate::workspace_state::{change, set_store_for_test};

    fn wakes_of<G: Global>(cx: &mut App) -> Rc<Cell<usize>> {
        let wakes = Rc::new(Cell::new(0));
        let counted = wakes.clone();
        cx.observe_global::<G>(move |_| counted.set(counted.get() + 1))
            .detach();
        wakes
    }

    #[gpui::test]
    fn what_watches_git_and_the_services_is_woken_only_when_a_worktree_or_project_is_gone(
        cx: &mut TestAppContext,
    ) {
        let (_folder, store) = store_with_one_project();
        let project = ProjectId::new("/repos/demo");
        cx.update(|cx| {
            set_store_for_test(store, cx);
            let feature = WorktreeId::new("/repos/feature");
            hear_status_for_test(feature, WorktreeStatus::default(), cx);
            services::hear(project.clone(), ProjectServices::default(), cx);
        });
        let (git, services) = cx.update(|cx| (wakes_of::<GitState>(cx), wakes_of::<Services>(cx)));

        cx.update(forget_unlisted);
        assert_eq!((git.get(), services.get()), (0, 0));

        cx.update(|cx| {
            change(cx, |store| store.remove_project(&project));
            forget_unlisted(cx);
        });
        assert_eq!((git.get(), services.get()), (1, 1));
    }
}
