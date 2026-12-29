//! What a row does whose path another project lists too, as after a `cp -R` of a repository.

use std::path::{Path, PathBuf};
use std::process::Command;

use gpui::{Modifiers, MouseButton, VisualTestContext};
use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::WorktreeId;

use super::refresh::refresh_project_on_request;
use crate::test_support::drawn_elements::{bounds_of, click};
use crate::test_support::scratch_project::{Scratch, git, scratch};
use crate::workspace::tests::show_window_in;
use crate::workspace_state::{change, saved_workspace};

struct Copied {
    scratch: Scratch,
    copy: PathBuf,
    feat: PathBuf,
}

fn copied() -> Copied {
    let mut scratch = scratch();
    let feat = scratch.create("feat");
    let copy = scratch.root.join("copy");
    let copying = Command::new("cp")
        .arg("-R")
        .args([&scratch.repository, &copy])
        .status();
    assert!(copying.unwrap().success());
    let listing = scratch.cx.update(|cx| {
        change(cx, |store| store.add_project(&copy, None));
        refresh_project_on_request(ProjectId::new(&copy), cx)
    });
    scratch.finish(listing);
    Copied {
        scratch,
        copy,
        feat,
    }
}

impl Copied {
    fn projects_listing_feat(&mut self) -> Vec<ProjectId> {
        let feat = WorktreeId::new(&self.feat);
        self.scratch.cx.update(|cx| {
            let worktrees = &saved_workspace(cx).unwrap().worktrees;
            let rows = worktrees.iter().filter(|it| *it.id() == feat);
            rows.map(|it| it.project_id.clone()).collect()
        })
    }

    fn mark_pre_delete_hook_of_the_original(&mut self) {
        let hook = self.scratch.marking("original-hook");
        self.scratch.change_settings(|it| it.pre_delete_hook = hook);
    }
}

fn has_branch(repository: &Path, branch: &str) -> bool {
    !git(repository, &["branch", "--list", branch]).is_empty()
}

#[test]
fn removing_a_copys_row_is_refused_and_leaves_the_originals_worktree_and_branch() {
    let mut copied = copied();
    let (original, copy) = (copied.scratch.repository.clone(), copied.copy.clone());
    let both = [ProjectId::new(&original), ProjectId::new(&copy)];
    assert_eq!(copied.projects_listing_feat(), both);
    copied.mark_pre_delete_hook_of_the_original();
    let window = show_window_in(&mut copied.scratch.cx);
    let mut drawn = VisualTestContext::from_window(window.into(), &copied.scratch.cx);
    drawn.run_until_parked();

    // Both rows have the selector; the bounds are the last drawn's, the copy's.
    let row = format!("worktree-row {}", copied.feat.display());
    let at = bounds_of(&row, &mut drawn).unwrap().center();
    drawn.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    drawn.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    drawn.run_until_parked();
    let item = |index: usize| format!("context-menu-item {index}");
    let remove = (0..40)
        .rev()
        .find(|index| bounds_of(&item(*index), &mut drawn).is_some())
        .unwrap();
    click(&item(remove), &mut drawn);
    copied.scratch.until(|cx| cx.has_pending_prompt());
    let answer = "Remove Worktree and Branch";
    copied.scratch.cx.simulate_prompt_answer(answer);
    copied.scratch.until(|cx| cx.has_pending_prompt());
    let title = copied.scratch.cx.pending_prompt().unwrap().0;

    assert_eq!(title, "Worktree not removed: something else is at its path");
    assert_eq!(copied.projects_listing_feat(), both);
    assert!(copied.feat.join(".git").exists());
    assert!(!copied.scratch.root.join("original-hook").exists());
    assert!(has_branch(&original, "feat") && has_branch(&copy, "feat"));
}
