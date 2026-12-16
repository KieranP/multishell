//! `tabs open-file` and `tabs open-all-changes`, a tab made or turned to in
//! its worktree, which need not be the one shown; `tabs step`, its bar's arrow.

use std::path::Path;

use gpui::{App, Context, Entity};
use multishell_core::model::tabs::{TabId, TabRef};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_daemon::control::{ControlRefusal, ControlReply, control_id, wire_uuid};
use multishell_daemon::{Client, WindowAsk};
use serde_json::json;
use uuid::Uuid;

use super::main_window_state::refusal_to_read_in_main_window;
use super::{json_reply, known_worktree, main_window};
use crate::detail_cover::is_detail_covered;
use crate::files::{AllChangesTab, BarRefusal, FileTab};
use crate::workspace::{Workspace, open_file_tab_for_helper};
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::{shown_creation, stage_of};

/// Replied once the worktree's host has judged the file.
pub(super) fn open_file_tab(
    worktree_id: String,
    path: String,
    ask: WindowAsk,
    client: Client,
    cx: &mut App,
) {
    let worktree = match known_worktree(&worktree_id, cx) {
        Ok(worktree) => worktree,
        Err(refusal) => {
            return client.answer_window_request(ask, ControlReply::refused(refusal));
        }
    };
    let opening = open_file_tab_for_helper(&worktree, &path, cx);
    cx.spawn(async move |cx| {
        let opened = opening.await;
        let reply = cx.update(|cx| match opened {
            Some(tab) => tab_reply(tab),
            None => ControlReply::refused(unopened_file_refusal(
                known_worktree(&worktree_id, cx).is_ok(),
                worktree_id,
                path,
            )),
        });
        client.answer_window_request(ask, reply);
    })
    .detach();
}

/// The worktree removed while its host judged the file is named, not the file.
fn unopened_file_refusal(
    is_worktree_kept: bool,
    worktree_id: String,
    path: String,
) -> ControlRefusal {
    if is_worktree_kept {
        ControlRefusal::FileNotOpenable { path }
    } else {
        ControlRefusal::NoWorktree { id: worktree_id }
    }
}

pub(super) fn open_all_changes_tab(worktree_id: &str, cx: &mut App) -> ControlReply {
    let opened = known_worktree(worktree_id, cx).and_then(|worktree| {
        change(cx, |store| store.open_all_changes_tab(&worktree))
            .flatten()
            .map(|tab| tab.id)
            .ok_or_else(|| ControlRefusal::NoWorktree {
                id: worktree_id.to_owned(),
            })
    });
    match opened {
        Ok(tab) => tab_reply(tab),
        Err(refusal) => ControlReply::refused(refusal),
    }
}

fn tab_reply(tab: TabId) -> ControlReply {
    json_reply(&json!({ "tab": wire_uuid::text(tab.uuid()) }))
}

/// As a click on the bar's arrow; refused where it is greyed out or not drawn.
pub(super) fn step_to_change(id: Uuid, direction: CycleDirection, cx: &mut App) -> ControlReply {
    match step(id, direction, cx) {
        Ok(()) => ControlReply::done(),
        Err(refusal) => ControlReply::refused(refusal),
    }
}

fn step(id: Uuid, direction: CycleDirection, cx: &mut App) -> Result<(), ControlRefusal> {
    let reached = reach_file_tab(id, cx)?;
    let handle = main_window(cx).ok_or(ControlRefusal::NoWindow {})?;
    if let Some(refusal) = refusal_to_show_reached(id, &reached, cx) {
        return Err(refusal);
    }
    let refused = handle
        .update(cx, |workspace, _, cx| {
            match reached.view(workspace, cx)? {
                FileTabView::AllChanges(view) => Some(view.update(cx, |view, cx| {
                    let refusal = view.refusal_to_step(direction);
                    if refusal.is_none() {
                        view.step_change(direction, cx);
                    }
                    refusal
                })),
                FileTabView::File(view) => Some(view.update(cx, |view, cx| {
                    let refusal = view.refusal_to_step(direction, cx);
                    if refusal.is_none() {
                        view.step_change(direction, cx);
                    }
                    refusal
                })),
            }
        })
        .map_err(|_| ControlRefusal::NoWindow {})?;
    match refused {
        // The area settles a view for the tab on the next change; the helper asks again.
        None => Err(ControlRefusal::FileTabNotRead { id }),
        Some(Some(refusal)) => Err(bar_refusal(refusal, id)),
        Some(None) => Ok(()),
    }
}

/// A file or All changes tab as the saved workspace has it.
pub(super) struct ReachedFileTab {
    pub(super) tab: TabId,
    pub(super) worktree: WorktreeId,
    pub(super) is_all_changes: bool,
    pub(super) is_in_front: bool,
}

/// The view a tab area holds for a file or All changes tab.
pub(super) enum FileTabView {
    File(Entity<FileTab>),
    AllChanges(Entity<AllChangesTab>),
}

impl ReachedFileTab {
    /// `None` until the area settles a view for the tab, on its next change.
    pub(super) fn view(
        &self,
        workspace: &mut Workspace,
        cx: &mut Context<Workspace>,
    ) -> Option<FileTabView> {
        let area = workspace.tab_area_of(&self.worktree, cx)?;
        let area = area.read(cx);
        if self.is_all_changes {
            area.all_changes_tab(self.tab)
                .cloned()
                .map(FileTabView::AllChanges)
        } else {
            area.file_tab(self.tab).cloned().map(FileTabView::File)
        }
    }
}

pub(super) fn reach_file_tab(id: Uuid, cx: &App) -> Result<ReachedFileTab, ControlRefusal> {
    let tab = TabId::from_uuid(id);
    let workspace = saved_workspace(cx).ok_or(ControlRefusal::NoTab { id })?;
    let (worktree, group, is_all_changes) = match workspace.tab_ref(tab) {
        None => return Err(ControlRefusal::NoTab { id }),
        Some(TabRef::Terminal(_)) => return Err(ControlRefusal::TabShowsNoFile { id }),
        Some(TabRef::File(file)) => (file.worktree_id.clone(), file.group_id, false),
        Some(TabRef::AllChanges(all)) => (all.worktree_id.clone(), all.group_id, true),
    };
    let is_in_front = workspace
        .group(group)
        .is_some_and(|group| group.shown_tab_id == Some(tab));
    Ok(ReachedFileTab {
        tab,
        worktree,
        is_all_changes,
        is_in_front,
    })
}

pub(super) fn refusal_to_show_reached(
    id: Uuid,
    reached: &ReachedFileTab,
    cx: &mut App,
) -> Option<ControlRefusal> {
    if let Some(refusal) = refusal_to_read_in_main_window(cx) {
        return Some(refusal);
    }
    let selected = saved_workspace(cx).and_then(|it| it.selected_worktree_id.clone());
    let screen = Screen {
        selected: selected.as_ref(),
        is_covered: is_detail_covered(cx),
        staged: staged_in_place_of_tabs(selected.as_deref(), cx),
    };
    refusal_to_show(id, &reached.worktree, reached.is_in_front, &screen)
}

pub(super) fn bar_refusal(refusal: BarRefusal, id: Uuid) -> ControlRefusal {
    match refusal {
        BarRefusal::NotRead => ControlRefusal::FileTabNotRead { id },
        BarRefusal::ShowsImage => ControlRefusal::FileTabShowsImage { id },
        BarRefusal::ShowsNotice => ControlRefusal::FileTabShowsNotice { id },
        BarRefusal::ShowsRenderedPage => ControlRefusal::FileTabShowsRenderedPage { id },
        BarRefusal::NoChangeThatWay => ControlRefusal::NoChangeThatWay { id },
        BarRefusal::NotYetTaken => ControlRefusal::StepNotYetTaken { id },
    }
}

/// What the window draws where a worktree's tabs go.
struct Screen<'a> {
    selected: Option<&'a WorktreeId>,
    is_covered: bool,
    /// A worktree being created or removed, whose stage is drawn instead.
    staged: Option<&'a Path>,
}

/// The tab must be in front of its group in the worktree on screen, with no
/// stage drawn in place of that worktree's groups.
fn refusal_to_show(
    id: Uuid,
    worktree: &WorktreeId,
    is_in_front: bool,
    screen: &Screen,
) -> Option<ControlRefusal> {
    if screen.is_covered || screen.selected != Some(worktree) || !is_in_front {
        return Some(ControlRefusal::TabNotShown { id });
    }
    screen
        .staged
        .map(|staged| ControlRefusal::WorktreeNotReady {
            id: control_id::worktree(&staged.display().to_string()),
        })
}

fn staged_in_place_of_tabs<'a>(selected: Option<&'a Path>, cx: &'a App) -> Option<&'a Path> {
    shown_creation(cx)
        .filter(|creating| stage_of(creating, cx).is_some())
        .or_else(|| selected.filter(|selected| stage_of(selected, cx).is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_left_unopened_is_refused_by_its_path_unless_its_worktree_went_meanwhile() {
        assert_eq!(
            unopened_file_refusal(true, "w-1".to_owned(), "a.pdf".to_owned()),
            ControlRefusal::FileNotOpenable {
                path: "a.pdf".to_owned()
            }
        );
        assert_eq!(
            unopened_file_refusal(false, "w-1".to_owned(), "a.pdf".to_owned()),
            ControlRefusal::NoWorktree {
                id: "w-1".to_owned()
            }
        );
    }

    #[test]
    fn a_step_needs_its_tab_in_front_in_the_worktree_on_screen_with_no_stage_over_it() {
        let id = Uuid::from_u128(1);
        let worktree = WorktreeId::from("/repo");
        let other = WorktreeId::from("/repo-fix");
        let on_screen = Screen {
            selected: Some(&worktree),
            is_covered: false,
            staged: None,
        };
        let not_shown = Some(ControlRefusal::TabNotShown { id });

        assert_eq!(refusal_to_show(id, &worktree, true, &on_screen), None);
        assert_eq!(refusal_to_show(id, &worktree, false, &on_screen), not_shown);
        assert_eq!(refusal_to_show(id, &other, true, &on_screen), not_shown);
        let under_the_board = Screen {
            is_covered: true,
            ..on_screen
        };
        assert_eq!(
            refusal_to_show(id, &worktree, true, &under_the_board),
            not_shown
        );
        let staged = Screen {
            staged: Some(Path::new("/repo-new")),
            ..on_screen
        };
        assert_eq!(
            refusal_to_show(id, &worktree, true, &staged),
            Some(ControlRefusal::WorktreeNotReady {
                id: control_id::worktree("/repo-new")
            })
        );
    }

    #[test]
    fn a_tab_is_answered_as_the_swift_app_printed_it() {
        let tab = TabId::from_uuid(uuid::Uuid::from_u128(0xABCD));
        assert_eq!(
            tab_reply(tab).output.as_deref(),
            Some("{\n  \"tab\" : \"00000000-0000-0000-0000-00000000ABCD\"\n}")
        );
    }
}
