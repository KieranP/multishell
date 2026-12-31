//! The helper's requests to open, select, close, move, resize and rename a tab. See
//! docs/develop/helper.md.

use gpui::App;
use multishell_core::model::tabs::{TabId, TabRef};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::layout::TabPlacement;
use multishell_core::store::WorkspaceStore;
use multishell_daemon::control::{
    ControlRefusal, ControlReply, NewTabOrder, PaneProgramOrder, WorktreeControlId,
};
use serde_json::json;
use uuid::Uuid;

use super::lookups::{
    in_main_window, invalid_value, named_terminal_tab, named_terminal_tab_in, named_worktree_id,
    named_worktree_ready_for_a_tab, refuse_missing_folder, refuse_staged, refuse_working_agent,
    requested_agent,
};
use super::shell_start::OpenedPane;
use super::tab_descriptions::show_tab;
use super::{refused_unless_in_view, unless_alerted};
use crate::agent_launch;
use crate::shared_settings::turned_to_selected_worktree;
use crate::tabs::{MINIMUM_PANE_LENGTH, ShareRefusal, drawn_length, share_refusal, split_room};
use crate::workspace::{PanePlace, open_workspace, with_open_workspace};
use crate::workspace_state::{change, saved_workspace};

/// In its worktree's tabs, which need not be the ones shown.
pub(super) fn new_tab(order: &NewTabOrder, cx: &mut App) -> Result<OpenedPane, ControlRefusal> {
    let worktree = named_worktree_ready_for_a_tab(&order.worktree, cx)?;
    let agent = requested_agent(&order.program, &worktree, cx)?;
    let PaneProgramOrder { command, task, .. } = order.program.clone();
    let open = |cx: &mut App| {
        in_main_window(cx, |workspace, _, cx| {
            workspace.tab_area_of(&worktree, cx)?;
            match &agent {
                Some(agent) => {
                    agent_launch::open_agent_tab(&worktree, None, agent, task.as_deref(), cx)
                }
                None => change(cx, |store| store.open_tab(&worktree, None, command)).flatten(),
            }
        })
    };
    let tab = unless_alerted(open, cx)??.ok_or_else(|| ControlRefusal::NoWorktree {
        id: order.worktree.clone(),
    })?;
    Ok(OpenedPane {
        pane: tab.focused_session_id,
        printed: json!({
            "pane": tab.focused_session_id.to_string(),
            "tab": tab.id.to_string(),
        }),
    })
}

pub(super) fn select_tab(id: Uuid, cx: &mut App) -> Result<(), ControlRefusal> {
    let select = |cx: &mut App| {
        let shown = in_main_window(cx, |it, _, cx| it.show_tab(TabId::from_uuid(id), cx))?;
        refused_unless_in_view(shown, ControlRefusal::NoTab { id })
    };
    unless_alerted(select, cx)?
}

pub(super) fn close_tab(id: Uuid, force: bool, cx: &mut App) -> Result<(), ControlRefusal> {
    let tab = TabId::from_uuid(id);
    let Some(found) = saved_workspace(cx).and_then(|it| it.tab_ref(tab)) else {
        return Err(ControlRefusal::NoTab { id });
    };
    let sessions = match found {
        TabRef::Terminal(terminal) => terminal.session_ids(),
        TabRef::AllChanges(_) | TabRef::File(_) => Vec::new(),
    };
    refuse_working_agent(&sessions, force, cx)?;
    change(cx, |store| store.close_tab(tab));
    Ok(())
}

pub(super) fn move_tab(
    id: Uuid,
    placement: TabPlacement,
    anchor: Uuid,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    change(cx, |store| moved_beside(store, id, placement, anchor))
        .ok_or(ControlRefusal::NoWindow {})?
}

fn moved_beside(
    store: &mut WorkspaceStore,
    id: Uuid,
    placement: TabPlacement,
    anchor: Uuid,
) -> Result<(), ControlRefusal> {
    let (tab, other) = (TabId::from_uuid(id), TabId::from_uuid(anchor));
    let workspace = store.workspace();
    let moving = workspace.tab_ref(tab).ok_or(ControlRefusal::NoTab { id })?;
    let beside = workspace
        .tab_ref(other)
        .ok_or(ControlRefusal::NoTab { id: anchor })?;
    if moving.worktree_id() != beside.worktree_id() {
        return Err(ControlRefusal::TabInAnotherWorktree { id: anchor });
    }
    // A move that changes nothing, beside itself say, is done.
    store.move_tab(tab, placement, other);
    Ok(())
}

pub(super) fn move_tab_to_new_group(id: Uuid, cx: &mut App) -> Result<(), ControlRefusal> {
    let tab = TabId::from_uuid(id);
    let workspace = saved_workspace(cx).ok_or(ControlRefusal::NoWindow {})?;
    let Some(group) = workspace.tab_ref(tab).map(|it| it.group_id()) else {
        return Err(ControlRefusal::NoTab { id });
    };
    if workspace.tabs_in_group(group).len() < 2 {
        return Err(ControlRefusal::OnlyTabInGroup { id });
    }
    let made = change(cx, |store| {
        store.move_tab_to_new_group(tab, TabPlacement::After, group)
    });
    match made.flatten() {
        Some(_) => Ok(()),
        None => Err(ControlRefusal::TabNotMoved { id }),
    }
}

pub(super) fn move_tab_to_worktree(
    id: Uuid,
    worktree: &WorktreeControlId,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    let tab = TabId::from_uuid(id);
    let workspace = saved_workspace(cx).ok_or(ControlRefusal::NoWindow {})?;
    let from = named_terminal_tab_in(workspace, id)?.worktree_id.clone();
    let to = named_worktree_id(worktree, cx)?;
    if from == to {
        return Err(ControlRefusal::TabAlreadyThere { id });
    }
    refuse_staged(&from, cx)?;
    refuse_staged(&to, cx)?;
    refuse_missing_folder(&to, cx)?;
    let move_tab = |cx: &mut App| match change(cx, |store| store.move_tab_to_worktree(tab, &to)) {
        Some(true) => {
            turned_to_selected_worktree(cx);
            Ok(())
        }
        _ => Err(ControlRefusal::TabNotMoved { id }),
    };
    unless_alerted(move_tab, cx)?
}

fn refusal_of_shares(refusal: ShareRefusal, shares: &[f64]) -> ControlRefusal {
    match refusal {
        ShareRefusal::WrongCount { expected } => ControlRefusal::WrongShareCount { expected },
        ShareRefusal::Unusable => {
            let shares: Vec<String> = shares.iter().map(f64::to_string).collect();
            invalid_value("SHARE", shares.join(" "))
        }
        ShareRefusal::BelowMinimum => ControlRefusal::ShareBelowMinimum {
            points: MINIMUM_PANE_LENGTH,
        },
    }
}

/// The width the groups share, from the area as last laid out.
fn group_room(worktree: &WorktreeId, count: usize, cx: &App) -> Option<f64> {
    let area = open_workspace(cx)?.made_tab_area(worktree)?;
    let width = f64::from(area.read(cx).width());
    (width > 0.0).then(|| split_room(width, count))
}

pub(super) fn resize_groups(
    worktree: &WorktreeControlId,
    shares: &[f64],
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    let id = named_worktree_id(worktree, cx)?;
    let workspace = saved_workspace(cx).ok_or(ControlRefusal::NoWindow {})?;
    let count = workspace.groups_in(&id).count();
    if count == 0 {
        return Err(ControlRefusal::NoGroups {
            id: worktree.to_owned(),
        });
    }
    if let Some(refusal) = share_refusal(shares, count, group_room(&id, count, cx)) {
        return Err(refusal_of_shares(refusal, shares));
    }
    change(cx, |store| store.set_group_weights(shares, &id));
    Ok(())
}

pub(super) fn resize_split(
    tab: Uuid,
    path: &[usize],
    shares: &[f64],
    cx: &mut App,
) -> Result<ControlReply, ControlRefusal> {
    let found = named_terminal_tab(tab, cx)?.clone();
    let Some((axis, children)) = found.root.split_at(path) else {
        return Err(ControlRefusal::NoSplit {
            id: tab,
            path: path.to_vec(),
        });
    };
    let workspace = open_workspace(cx);
    let length = workspace.and_then(|workspace| {
        drawn_length(children, axis, |pane| {
            match workspace.place_of_pane(pane, cx) {
                PanePlace::Shown(bounds) => bounds,
                PanePlace::Nowhere | PanePlace::OffScreen => None,
            }
        })
    });
    if let Some(refusal) = share_refusal(shares, children.len(), length) {
        return Err(refusal_of_shares(refusal, shares));
    }
    change(cx, |store| store.set_split_weights(shares, path, found.id));
    show_tab(tab, cx)
}

pub(super) fn rename_tab(
    id: Uuid,
    title: Option<&str>,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    let found = named_terminal_tab(id, cx)?;
    let (tab, worktree) = (found.id, found.worktree_id.clone());
    let renamed_in_its_area = with_open_workspace(cx, |workspace, window, cx| {
        let area = workspace.made_tab_area(&worktree)?.clone();
        area.update(cx, |area, cx| {
            area.rename_from_outside(tab, title, window, cx);
        });
        Some(())
    });
    if renamed_in_its_area.flatten().is_none() {
        change(cx, |store| store.set_custom_title(tab, title));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window_requests::tests::REPOSITORY;
    use crate::workspace::tests::store_with_one_project;

    #[test]
    fn a_tab_moved_beside_itself_is_done_with_nothing_moved() {
        let (_folder, mut store) = store_with_one_project();
        let repository = WorktreeId::new(REPOSITORY);
        let tab = store.open_tab(&repository, None, None).unwrap();

        let moved = moved_beside(
            &mut store,
            tab.id.uuid(),
            TabPlacement::Before,
            tab.id.uuid(),
        );

        assert_eq!(moved, Ok(()));
    }
}
