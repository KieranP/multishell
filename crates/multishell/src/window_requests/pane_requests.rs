//! The helper's requests to split, select and close a pane. See docs/develop/helper.md.

use gpui::App;
use multishell_core::model::tabs::TerminalTab;
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::PaneId;
use multishell_daemon::control::{ControlRefusal, PaneProgramOrder, SplitPaneOrder};
use serde_json::json;
use uuid::Uuid;

use super::lookups::{
    in_main_window, named_pane, named_terminal_tab_in, not_ready, refuse_missing_folder,
    refuse_working_agent, requested_agent,
};
use super::shell_start::OpenedPane;
use super::{refused_unless_in_view, unless_alerted};
use crate::workspace::uncovered_selected_worktree;
use crate::workspace_state::{change, saved_workspace};
use crate::{agent_launch, worktrees};

/// The pane the helper was called from, `None` where this app holds no such
/// pane, as a debug helper run in a release app's tab.
fn calling_pane(order: &SplitPaneOrder, workspace: &SavedWorkspace) -> Option<PaneId> {
    let pane = PaneId::from_uuid(order.pane_id?);
    workspace.tab_owning(pane).is_some().then_some(pane)
}

/// The tab to split: the calling pane's, the one named, else the one shown in
/// the worktree in view.
fn tab_to_split(
    order: &SplitPaneOrder,
    workspace: &SavedWorkspace,
    in_view: Option<&WorktreeId>,
) -> Result<TerminalTab, ControlRefusal> {
    if let Some(tab) = calling_pane(order, workspace).and_then(|it| workspace.tab_owning(it)) {
        return Ok(tab.clone());
    }
    if let Some(tab) = order.tab_id {
        return named_terminal_tab_in(workspace, tab).cloned();
    }
    let shown = in_view
        .and_then(|worktree| workspace.focused_group(worktree))
        .and_then(|group| workspace.shown_tab_ref(group))
        .ok_or(ControlRefusal::NothingInView {})?;
    named_terminal_tab_in(workspace, shown.id().uuid()).cloned()
}

/// The tab a split order may split. A missing one is refused before one mid-stage is.
fn splittable_tab(
    order: &SplitPaneOrder,
    workspace: &SavedWorkspace,
    in_view: Option<&WorktreeId>,
    has_stage: impl Fn(&WorktreeId) -> bool,
) -> Result<TerminalTab, ControlRefusal> {
    let tab = tab_to_split(order, workspace, in_view)?;
    if has_stage(&tab.worktree_id) {
        return Err(not_ready(&tab.worktree_id));
    }
    Ok(tab)
}

/// The new pane takes the focus only in the tab in view, so a user coming
/// back to another keeps theirs.
pub(super) fn split_pane(
    order: &SplitPaneOrder,
    cx: &mut App,
) -> Result<OpenedPane, ControlRefusal> {
    let workspace = saved_workspace(cx).ok_or(ControlRefusal::NoWindow {})?;
    let in_view = uncovered_selected_worktree(cx);
    let has_stage = |id: &WorktreeId| worktrees::has_stage(id, cx);
    let tab = splittable_tab(order, workspace, in_view, has_stage)?;
    refuse_missing_folder(&tab.worktree_id, cx)?;
    let agent = requested_agent(&order.program, &tab.worktree_id, cx)?;
    let workspace = saved_workspace(cx).ok_or(ControlRefusal::NoWindow {})?;
    let is_in_view = uncovered_selected_worktree(cx) == Some(&tab.worktree_id)
        && workspace.active_tab(&tab.worktree_id).map(|it| it.id) == Some(tab.id);
    let target = calling_pane(order, workspace).unwrap_or(tab.focused_session_id);
    let PaneProgramOrder { command, task, .. } = order.program.clone();
    let axis = order.axis;
    let split = |cx: &mut App| {
        in_main_window(cx, |workspace, _, cx| {
            workspace.tab_area_of(&tab.worktree_id, cx);
            match &agent {
                Some(agent) => {
                    let task = task.as_deref();
                    agent_launch::split_agent_pane(target, axis, agent, task, is_in_view, cx)
                }
                None => change(cx, |store| {
                    store.split_pane(target, axis, command, is_in_view)
                })
                .flatten(),
            }
        })
    };
    let pane = unless_alerted(split, cx)??.ok_or(ControlRefusal::NoTab { id: tab.id.uuid() })?;
    Ok(OpenedPane {
        pane,
        printed: json!({ "pane": pane.to_string() }),
    })
}

pub(super) fn select_pane(id: Uuid, cx: &mut App) -> Result<(), ControlRefusal> {
    let select = |cx: &mut App| {
        let shown = in_main_window(cx, |it, _, cx| it.show_pane(PaneId::from_uuid(id), cx))?;
        refused_unless_in_view(shown, ControlRefusal::NoPane { id })
    };
    unless_alerted(select, cx)?
}

/// Refused over a working agent unless `force`, as quitting is.
pub(super) fn close_pane(id: Uuid, force: bool, cx: &mut App) -> Result<(), ControlRefusal> {
    let pane = named_pane(id, cx)?;
    refuse_working_agent(&[pane], force, cx)?;
    change(cx, |store| store.close_session(pane));
    Ok(())
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::{Project, ProjectId};
    use multishell_core::model::worktree::Worktree;
    use multishell_core::shared::layout::SplitAxis;
    use multishell_core::store::{StateFile, WorkspaceStore};
    use multishell_test_support::scratch::scratch_dir;
    use std::path::Path;

    use super::*;
    use crate::window_requests::tab_requests::close_tab;
    use crate::window_requests::tests::{FEATURE, REPOSITORY, a_pane_in_each_worktree};
    use crate::worktrees::{Stage, begin_stage_for_test};

    fn order(tab_id: Option<Uuid>, agent_id: Option<&str>) -> SplitPaneOrder {
        SplitPaneOrder {
            axis: SplitAxis::Horizontal,
            tab_id,
            pane_id: None,
            program: PaneProgramOrder {
                agent_id: agent_id.map(str::to_owned),
                task: None,
                command: None,
            },
        }
    }

    fn store_of_one_worktree(folder: &Path) -> (WorkspaceStore, Worktree) {
        let project = Project::new(Path::new("/code/widgets"));
        let worktree = Worktree::new(project.folder(), project.id().clone(), "a".to_owned());
        let state = StateFile::new(folder.join("state.json"));
        let workspace = SavedWorkspace {
            projects: vec![project],
            worktrees: vec![worktree.clone()],
            ..SavedWorkspace::default()
        };
        state.save(&workspace).unwrap();
        let (store, error) =
            WorkspaceStore::restored_from(StateFile::new(folder.join("state.json")));
        assert!(error.is_none(), "{error:?}");
        (store, worktree)
    }

    #[test]
    fn a_split_of_a_missing_tab_is_refused_for_the_tab_before_its_agent() {
        let missing = Uuid::new_v4();
        let refusal = splittable_tab(
            &order(Some(missing), Some("claude")),
            &SavedWorkspace::default(),
            None,
            |_| false,
        );
        assert_eq!(refusal.err(), Some(ControlRefusal::NoTab { id: missing }));
    }

    #[test]
    fn a_calling_pane_the_app_does_not_hold_splits_the_tab_in_view() {
        let folder = scratch_dir("pane-requests");
        let (mut store, worktree) = store_of_one_worktree(folder.path());
        let tab = store.open_tab(worktree.id(), None, None).unwrap();
        store.select_worktree(Some(worktree.id()));
        let unknown = SplitPaneOrder {
            pane_id: Some(Uuid::new_v4()),
            ..order(None, None)
        };

        let split = splittable_tab(&unknown, store.workspace(), Some(worktree.id()), |_| false);

        assert_eq!(split.map(|it| it.id), Ok(tab.id));
        assert_eq!(calling_pane(&unknown, store.workspace()), None);
    }

    #[test]
    fn a_file_or_all_changes_tab_is_refused_for_what_it_shows_where_a_terminals_is_needed() {
        let folder = scratch_dir("pane-requests");
        let (mut store, worktree) = store_of_one_worktree(folder.path());
        let terminal = store.open_tab(worktree.id(), None, None).unwrap().id;
        let all_changes = store.open_all_changes_tab(worktree.id()).unwrap().id.uuid();
        let file = store
            .open_file_tab("a.rs", worktree.id())
            .unwrap()
            .id
            .uuid();
        store.select_worktree(Some(worktree.id()));
        let reached = |id| named_terminal_tab_in(store.workspace(), id).map(|tab| tab.id);

        assert_eq!(reached(terminal.uuid()), Ok(terminal));
        assert_eq!(
            reached(file),
            Err(ControlRefusal::TabShowsAFile { id: file })
        );
        assert_eq!(
            reached(all_changes),
            Err(ControlRefusal::TabShowsAllChanges { id: all_changes })
        );
        assert_eq!(
            tab_to_split(&order(None, None), store.workspace(), Some(worktree.id()))
                .map(|tab| tab.id),
            Err(ControlRefusal::TabShowsAFile { id: file })
        );
    }

    #[test]
    fn a_split_in_a_worktree_elsewhere_mid_removal_is_refused_with_the_view_left_where_it_was() {
        let opened = a_pane_in_each_worktree();
        opened.cx.update(|cx| {
            let feature = &WorktreeId::new(FEATURE);
            let stage = Stage::RemovingWorktree {
                moves_to_trash: false,
            };
            begin_stage_for_test(feature, &ProjectId::new(REPOSITORY), stage, cx);
            let workspace = saved_workspace(cx).unwrap();
            let tab = workspace.tab_owning(opened.out_of_view).unwrap().id.uuid();

            let refusal = split_pane(&order(Some(tab), None), cx).err();

            assert_eq!(refusal, Some(not_ready(feature)));
            let workspace = saved_workspace(cx).unwrap();
            assert_eq!(workspace.sessions.len(), 2);
            let selected = workspace.selected_worktree_id.as_deref();
            assert_eq!(selected, Some(Path::new(REPOSITORY)));
        });
    }

    #[test]
    fn a_tab_or_pane_whose_agent_works_is_closed_only_when_forced() {
        type Close = fn(PaneId, bool, &mut App) -> Result<(), ControlRefusal>;
        let closes: [(&str, Close); 2] = [
            ("tabs close", |pane, force, cx| {
                let tab = saved_workspace(cx).unwrap().tab_owning(pane).unwrap().id;
                close_tab(tab.uuid(), force, cx)
            }),
            ("panes close", |pane, force, cx| {
                close_pane(pane.uuid(), force, cx)
            }),
        ];
        for (command, close) in closes {
            let mut opened = a_pane_in_each_worktree();
            let pane = opened.out_of_view;
            let working = multishell_daemon::SessionSummary {
                is_agent_working: true,
                ..Default::default()
            };
            opened.start_a_shell_in(pane, &working);
            let is_open = |cx: &App| saved_workspace(cx).unwrap().tab_owning(pane).is_some();

            opened.cx.update(|cx| {
                let refused = close(pane, false, cx);
                assert_eq!(refused, Err(ControlRefusal::AgentWorking {}), "{command}");
                assert!(is_open(cx), "{command}");
                assert_eq!(close(pane, true, cx), Ok(()), "{command}");
                assert!(!is_open(cx), "{command}");
            });
        }
    }
}
