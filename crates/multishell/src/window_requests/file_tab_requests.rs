//! `tabs open-file` and `tabs open-all-changes`, a tab made or turned to in
//! its worktree, which need not be the one shown; `tabs step`, its bar's arrow.

use gpui::{App, Context};
use multishell_core::model::tabs::{TabId, TabRef};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_daemon::control::{ControlRefusal, ControlReply, WorktreeControlId};
use serde_json::json;
use uuid::Uuid;

use super::json_reply;
use super::lookups::{in_main_window, named_worktree, named_worktree_id, not_ready};
use super::main_window_state::require_readable_main_window;
use super::pending_answer::PendingAnswer;
use crate::detail_cover::is_detail_covered;
use crate::files::BarRefusal;
use crate::tabs::FileTabView;
use crate::workspace::{Workspace, open_file_tab_for_helper};
use crate::workspace_state::{change, saved_workspace, selected_worktree_id};
use crate::worktrees::has_stage;

/// Replied once the worktree's host has judged the file.
pub(super) fn open_file_tab(
    worktree_id: WorktreeControlId,
    path: String,
    pending: PendingAnswer,
    cx: &mut App,
) {
    let opening = named_worktree_id(&worktree_id, cx)
        .map(|worktree| open_file_tab_for_helper(&worktree, &path, cx));
    pending.answer_with(cx, async move |cx| match opening?.await {
        Some(tab) => Ok(tab_reply(tab)),
        None => {
            let is_worktree_kept = cx.update(|cx| named_worktree(&worktree_id, cx).is_ok());
            Err(unopened_file_refusal(is_worktree_kept, worktree_id, path))
        }
    });
}

/// The worktree removed while its host judged the file is named, not the file.
fn unopened_file_refusal(
    is_worktree_kept: bool,
    worktree_id: WorktreeControlId,
    path: String,
) -> ControlRefusal {
    if is_worktree_kept {
        ControlRefusal::FileNotOpenable { path }
    } else {
        ControlRefusal::NoWorktree { id: worktree_id }
    }
}

pub(super) fn open_all_changes_tab(
    worktree_id: &WorktreeControlId,
    cx: &mut App,
) -> Result<ControlReply, ControlRefusal> {
    let worktree = named_worktree_id(worktree_id, cx)?;
    change(cx, |store| store.open_all_changes_tab(&worktree))
        .flatten()
        .map(|tab| tab_reply(tab.id))
        .ok_or_else(|| ControlRefusal::NoWorktree {
            id: worktree_id.to_owned(),
        })
}

fn tab_reply(tab: TabId) -> ControlReply {
    json_reply(&json!({ "tab": tab.to_string() }))
}

/// As a click on the bar's arrow; refused where it is greyed out or not drawn.
pub(super) fn step_to_change(
    id: Uuid,
    direction: CycleDirection,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    match shown_file_tab(id, cx)?.step_change_unless_refused(direction, cx) {
        Some(refusal) => Err(bar_refusal(refusal, id)),
        None => Ok(()),
    }
}

/// The view of a file or All changes tab on screen; a hidden one holds no rows.
pub(super) fn shown_file_tab(id: Uuid, cx: &mut App) -> Result<FileTabView, ControlRefusal> {
    let named = named_file_tab(id, cx)?;
    require_named_shown(id, &named, cx)?;
    in_main_window(cx, |workspace, _, cx| named.view(workspace, cx))?
        // The area settles a view for the tab on the next change; the helper asks again.
        .ok_or(ControlRefusal::FileTabNotRead { id })
}

/// A file or All changes tab as the saved workspace has it.
pub(super) struct NamedFileTab {
    tab: TabId,
    worktree: WorktreeId,
    is_in_front: bool,
}

impl NamedFileTab {
    /// `None` until the area settles a view for the tab, on its next change.
    pub(super) fn view(
        &self,
        workspace: &mut Workspace,
        cx: &mut Context<Workspace>,
    ) -> Option<FileTabView> {
        let area = workspace.tab_area_of(&self.worktree, cx)?;
        area.read(cx).file_view(self.tab).cloned()
    }
}

pub(super) fn named_file_tab(id: Uuid, cx: &App) -> Result<NamedFileTab, ControlRefusal> {
    let tab = TabId::from_uuid(id);
    let workspace = saved_workspace(cx).ok_or(ControlRefusal::NoTab { id })?;
    let shown = match workspace.tab_ref(tab) {
        None => return Err(ControlRefusal::NoTab { id }),
        Some(TabRef::Terminal(_)) => return Err(ControlRefusal::TabShowsNoFile { id }),
        Some(shown @ (TabRef::File(_) | TabRef::AllChanges(_))) => shown,
    };
    let worktree = shown.worktree_id().clone();
    let is_in_front = workspace.is_shown_in_group(tab, shown.group_id());
    Ok(NamedFileTab {
        tab,
        worktree,
        is_in_front,
    })
}

pub(super) fn require_named_shown(
    id: Uuid,
    named: &NamedFileTab,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    require_readable_main_window(cx)?;
    let selected = selected_worktree_id(cx).cloned();
    let screen = Screen {
        selected: selected.as_ref(),
        is_covered: is_detail_covered(cx),
        has_stage: selected.as_ref().is_some_and(|it| has_stage(it, cx)),
    };
    match refusal_to_show(id, &named.worktree, named.is_in_front, &screen) {
        Some(refusal) => Err(refusal),
        None => Ok(()),
    }
}

pub(super) fn bar_refusal(refusal: BarRefusal, id: Uuid) -> ControlRefusal {
    match refusal {
        BarRefusal::GitNotFound => ControlRefusal::GitNotFound {},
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
    /// Whether a stage of its create or removal is drawn instead.
    has_stage: bool,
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
    screen.has_stage.then(|| not_ready(worktree))
}

#[cfg(test)]
mod tests {
    use multishell_daemon::control::{FindBarAction, control_id};
    use multishell_daemon::{ClientError, RequestFailure};

    use super::*;
    use crate::find::HasFindBar;
    use crate::window_requests::file_tab_find_requests::find_in_file_tab;
    use crate::workspace::tests::{REPOSITORY, store_with_one_project, window_over};

    #[test]
    fn a_step_or_find_on_a_file_unread_for_want_of_git_says_so_and_puts_up_no_find_bar() {
        let repository = &WorktreeId::new(REPOSITORY);
        let (_folder, mut store) = store_with_one_project();
        store.select_worktree(Some(repository));
        let tab = store.open_file_tab("a.rs", repository).unwrap().id;
        let (cx, window) = window_over(store);
        cx.run_until_parked();
        let id = tab.uuid();
        let ask = |cx: &mut App| {
            let open = FindBarAction::Open {
                text: "one".to_owned(),
            };
            [
                step_to_change(id, CycleDirection::Next, cx).err(),
                find_in_file_tab(id, &open, cx).err(),
            ]
        };
        let view = |cx: &mut App| {
            let named = named_file_tab(id, cx).unwrap();
            let view = window.update(cx, |workspace, _, cx| named.view(workspace, cx));
            match view.unwrap() {
                Some(FileTabView::File(view)) => view,
                _ => panic!("a file's tab has its view"),
            }
        };

        cx.update(|cx| {
            let not_read = Some(ControlRefusal::FileTabNotRead { id });
            assert_eq!(ask(cx), [not_read.clone(), not_read]);

            let no_git = ClientError::Refused(RequestFailure::NoGit);
            view(cx).update(cx, |view, cx| view.note_read_failed(&no_git, cx));

            let git_not_found = Some(ControlRefusal::GitNotFound {});
            assert_eq!(ask(cx), [git_not_found.clone(), git_not_found]);
            assert_eq!(view(cx).read(cx).find_bar_text(), None);
        });
    }

    #[test]
    fn a_file_left_unopened_is_refused_by_its_path_unless_its_worktree_went_meanwhile() {
        assert_eq!(
            unopened_file_refusal(true, "w-1".into(), "a.pdf".to_owned()),
            ControlRefusal::FileNotOpenable {
                path: "a.pdf".to_owned()
            }
        );
        assert_eq!(
            unopened_file_refusal(false, "w-1".into(), "a.pdf".to_owned()),
            ControlRefusal::NoWorktree { id: "w-1".into() }
        );
    }

    #[test]
    fn a_step_needs_its_tab_in_front_in_the_worktree_on_screen_with_no_stage_over_it() {
        let id = Uuid::from_u128(1);
        let worktree = WorktreeId::new("/repo");
        let other = WorktreeId::new("/repo-fix");
        let on_screen = Screen {
            selected: Some(&worktree),
            is_covered: false,
            has_stage: false,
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
            has_stage: true,
            ..on_screen
        };
        assert_eq!(
            refusal_to_show(id, &worktree, true, &staged),
            Some(ControlRefusal::WorktreeNotReady {
                id: control_id::worktree("/repo")
            })
        );
    }

    #[test]
    fn a_tab_is_answered_by_its_id_in_upper_case() {
        let tab = TabId::from_uuid(Uuid::from_u128(0xABCD));
        assert_eq!(
            tab_reply(tab).output.as_deref(),
            Some("{\n  \"tab\" : \"00000000-0000-0000-0000-00000000ABCD\"\n}")
        );
    }
}
