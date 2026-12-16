//! What choosing a row does, once the switcher is down: select the place
//! and reveal it in the sidebar, run the menu item, or ask for the file.

use gpui::{App, Context, Window};
use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::{Worktree, WorktreeId};

use super::recent::recent_worktrees;
use super::rows::SwitcherTarget;
use crate::alert_words::AlertWords;
use crate::files_panel::{FileOpening, PanelPage};
use crate::menus::{MenuCommand, MenuFacts, listed_items, menu_item_at};
use crate::workspace::{Shown, Workspace};
use crate::workspace_state::saved_workspace;
use crate::worktrees::stage_of;

/// What choosing a row came to, which a request answers by.
#[derive(Debug, PartialEq)]
pub(crate) enum SwitcherChoice {
    Done,
    /// To run once the window is let go, which the item may ask for itself.
    MenuItem(MenuCommand),
    /// A file to open, by the rule of a click or of the helper.
    OpeningFile(FileOpening),
    NoMenuItem(Vec<String>),
    /// Greyed since the switcher opened.
    MenuItemDisabled(Vec<String>),
    ProjectWithNoWorktree(ProjectId),
    /// The row led to a worktree, tab or pane gone since it was listed.
    RowGone,
    /// Being created or removed, or showing a failed stage.
    WorktreeNotReady(WorktreeId),
    /// Its worktree's folder is missing or not answering, which the caller says.
    FolderRefused(AlertWords),
}

impl SwitcherChoice {
    /// A click on the row beeps. A worktree not ready says why in its stage
    /// or an alert.
    pub(crate) fn leads_nowhere(&self) -> bool {
        match self {
            SwitcherChoice::MenuItemDisabled(_)
            | SwitcherChoice::NoMenuItem(_)
            | SwitcherChoice::ProjectWithNoWorktree(_)
            | SwitcherChoice::RowGone => true,
            SwitcherChoice::Done
            | SwitcherChoice::MenuItem(_)
            | SwitcherChoice::OpeningFile(_)
            | SwitcherChoice::WorktreeNotReady(_)
            | SwitcherChoice::FolderRefused(_) => false,
        }
    }
}

/// The keyboard goes back to the pane whatever the row led to, the switcher
/// having held it.
pub(crate) fn choose(
    workspace: &mut Workspace,
    target: SwitcherTarget,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> SwitcherChoice {
    let choice = go_to(workspace, target, window, cx);
    workspace.return_keyboard(window, cx);
    choice
}

fn go_to(
    workspace: &mut Workspace,
    target: SwitcherTarget,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> SwitcherChoice {
    let Some(worktree) = worktree_chosen(&target, cx) else {
        return match target {
            SwitcherTarget::Command(path) => menu_item(path, workspace, window, cx),
            SwitcherTarget::Project(id) if project_exists(&id, cx) => {
                SwitcherChoice::ProjectWithNoWorktree(id)
            }
            _ => SwitcherChoice::RowGone,
        };
    };
    if stage_of(&worktree, cx).is_some() {
        return SwitcherChoice::WorktreeNotReady(worktree);
    }
    let shown = match target {
        SwitcherTarget::AllChangesTab(id) | SwitcherTarget::FileTab(id) => {
            workspace.show_tab(id.uuid(), cx)
        }
        SwitcherTarget::Pane(id) => workspace.show_pane(id.uuid(), cx),
        SwitcherTarget::File { path, worktree } => {
            return SwitcherChoice::OpeningFile(FileOpening {
                worktree,
                path,
                line: None,
                found: None,
                page: PanelPage::Files,
            });
        }
        SwitcherTarget::Project(_) | SwitcherTarget::Worktree(_) | SwitcherTarget::Command(_) => {
            workspace.show_worktree(&worktree, cx)
        }
    };
    match shown {
        Shown::InView => SwitcherChoice::Done,
        Shown::Gone => SwitcherChoice::RowGone,
        Shown::FolderRefused(words) => SwitcherChoice::FolderRefused(words),
    }
}

/// As a click on the item would, on the pane the switcher was over.
fn menu_item(
    path: Vec<String>,
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> SwitcherChoice {
    let items = listed_items(&MenuFacts::of(workspace, window, cx));
    let Some(item) = menu_item_at(&path, &items) else {
        return SwitcherChoice::NoMenuItem(path);
    };
    if !item.can_act {
        return SwitcherChoice::MenuItemDisabled(path);
    }
    workspace.return_keyboard(window, cx);
    SwitcherChoice::MenuItem(item.command.clone())
}

fn project_exists(id: &ProjectId, cx: &App) -> bool {
    saved_workspace(cx).is_some_and(|workspace| workspace.project(id).is_some())
}

/// Where a row leads, `None` where that has gone since it was listed; a
/// command leads to no worktree.
fn worktree_chosen(target: &SwitcherTarget, cx: &App) -> Option<WorktreeId> {
    let workspace = saved_workspace(cx)?;
    let id = match target {
        SwitcherTarget::Command(_) => return None,
        SwitcherTarget::File { worktree, .. } | SwitcherTarget::Worktree(worktree) => {
            worktree.clone()
        }
        SwitcherTarget::AllChangesTab(id) | SwitcherTarget::FileTab(id) => {
            workspace.tab_ref(*id)?.worktree_id().clone()
        }
        SwitcherTarget::Pane(id) => workspace.tab_owning(*id)?.worktree_id.clone(),
        SwitcherTarget::Project(id) => {
            let worktrees: Vec<&Worktree> = workspace.worktrees_of(id).collect();
            return preferred_worktree(&worktrees, recent_worktrees(cx)).map(|it| it.id().clone());
        }
    };
    workspace.worktree(&id).map(|it| it.id().clone())
}

/// The project's worktree turned to last, else its main one, else its first.
pub(crate) fn preferred_worktree<'a>(
    worktrees: &[&'a Worktree],
    recent: &[WorktreeId],
) -> Option<&'a Worktree> {
    recent
        .iter()
        .find_map(|id| worktrees.iter().find(|it| it.id() == id))
        .or_else(|| worktrees.iter().find(|it| it.is_primary))
        .or_else(|| worktrees.first())
        .copied()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;

    fn worktree(folder: &str, is_primary: bool) -> Worktree {
        let mut worktree = Worktree::new(Path::new(folder), PathBuf::from("/p"), "abc".to_owned());
        worktree.is_primary = is_primary;
        worktree
    }

    #[test]
    fn a_project_row_goes_to_its_worktree_turned_to_last_else_its_main_one() {
        let main = worktree("/p", true);
        let fix = worktree("/p-fix", false);
        let worktrees = [&fix, &main];
        let recent = [PathBuf::from("/elsewhere"), PathBuf::from("/p-fix")];
        assert_eq!(preferred_worktree(&worktrees, &recent), Some(&fix));
        assert_eq!(preferred_worktree(&worktrees, &[]), Some(&main));
        assert_eq!(preferred_worktree(&[], &recent), None);
    }
}
