//! How the workspace window is looked at, and which pane and worktree the user sees in it, as the
//! notifications, the git reads and the daemons are told.

use std::collections::HashSet;

use gpui::{App, Context, Global, Window};
use multishell_core::model::tabs::{TabRef, TerminalTab};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::PaneId;

use super::{Workspace, with_open_workspace, worktree_in_view};
use crate::app::log_failure;
use crate::hosts::Hosts;
use crate::notifications;
use crate::workspace_state::saved_workspace;

/// How the user has the workspace window, for whatever reads or tells less while nobody looks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct WindowLooks {
    /// A window of the app, Settings too, is the one in front.
    is_app_in_front: bool,
    /// On screen, another app's in front of it or not.
    is_window_visible: bool,
    always_reads_as_in_front: bool,
}

impl Global for WindowLooks {}

impl Workspace {
    /// For the app coming to the front or leaving it, from either window, and
    /// for this one being covered or shown.
    pub(super) fn follow_looks(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        tell_looks(window, cx);
        self.update_seen(cx);
        self.update_visible_panes(window, cx);
    }

    pub(super) fn update_seen(&mut self, cx: &mut App) {
        self.update_seen_worktree(cx);
        self.update_seen_pane(cx);
    }

    /// The focused pane of the tab in view, wherever the keyboard is.
    fn update_seen_pane(&mut self, cx: &mut App) {
        let looked_at = worktree_in_view(cx)
            .filter(|_| is_looked_at(cx))
            .and_then(|worktree| saved_workspace(cx)?.active_tab(worktree))
            .map(|tab| tab.focused_session_id);
        let left = self.seen_pane.filter(|pane| looked_at != Some(*pane));
        for (pane, is_seen) in [(left, false), (looked_at, true)] {
            if let Some(pane) = pane.and_then(|id| self.panes.read(cx).pane(id)).cloned() {
                cx.defer(move |cx| pane.update(cx, |pane, cx| pane.set_seen(is_seen, cx)));
            }
        }
        self.seen_pane = looked_at;
    }

    /// Unlike a pane looked at, there may be several, and behind another app.
    pub(super) fn update_visible_panes(&self, window: &Window, cx: &mut App) {
        let shown = worktree_in_view(cx).filter(|_| window.is_visible());
        let visible: HashSet<PaneId> = shown
            .zip(saved_workspace(cx))
            .into_iter()
            .flat_map(|(worktree, workspace)| workspace.shown_tabs(worktree))
            .filter_map(TabRef::terminal)
            .flat_map(TerminalTab::session_ids)
            .collect();
        self.panes
            .update(cx, |panes, cx| panes.tell_visible(&visible, cx));
    }

    /// Tells a host which of its worktrees is looked at, as it changes, so
    /// the worktree's own Done clears as a pane's does.
    fn update_seen_worktree(&mut self, cx: &App) {
        let in_view = worktree_in_view(cx).filter(|_| is_looked_at(cx));
        let looked_at = in_view.and_then(|worktree| {
            let host = saved_workspace(cx)?.host_of(worktree)?.remote_name();
            Some((host.map(str::to_owned), worktree.clone()))
        });
        if looked_at == self.seen_worktree {
            return;
        }
        if let Some((host, _)) = &self.seen_worktree
            && looked_at
                .as_ref()
                .is_none_or(|(next_host, _)| next_host != host)
        {
            send_seen_worktree(host.as_deref(), None, cx);
        }
        if let Some((host, worktree)) = &looked_at {
            send_seen_worktree(host.as_deref(), Some(worktree.clone()), cx);
        }
        self.seen_worktree = looked_at;
    }
}

/// The app is in front whichever of its windows has the keyboard, and this one on screen unless
/// wholly covered or minimized.
pub(super) fn tell_looks(window: &Window, cx: &mut App) {
    let (is_app_in_front, is_window_visible) = (cx.active_window().is_some(), window.is_visible());
    change_looks(cx, |looks| {
        looks.is_app_in_front = is_app_in_front;
        looks.is_window_visible = is_window_visible;
    });
    notifications::withdraw_in_view(cx);
}

/// For a shot or a script driving the helper, whose window never comes to the front.
pub(crate) fn always_read_as_in_front(cx: &mut App) {
    change_looks(cx, |looks| looks.always_reads_as_in_front = true);
}

#[cfg(test)]
pub(crate) fn set_app_in_front_for_test(is_in_front: bool, cx: &mut App) {
    change_looks(cx, |looks| looks.is_app_in_front = is_in_front);
}

/// Set only where it moves, as each change sends the daemons what to watch.
fn change_looks(cx: &mut App, change: impl FnOnce(&mut WindowLooks)) {
    let told = cx.try_global::<WindowLooks>().copied();
    let mut looks = told.unwrap_or_default();
    change(&mut looks);
    if told != Some(looks) {
        cx.set_global(looks);
    }
}

fn looks(cx: &App) -> WindowLooks {
    cx.try_global::<WindowLooks>().copied().unwrap_or_default()
}

/// The app is in front and the window shown: a pane in view there needs no banner.
pub(crate) fn is_looked_at(cx: &App) -> bool {
    let looks = looks(cx);
    looks.is_app_in_front && looks.is_window_visible
}

/// What git and the services are told, a run that never comes to the front reading as one that did.
pub(crate) fn reads_as_in_front(cx: &App) -> bool {
    let looks = looks(cx);
    looks.is_app_in_front || looks.always_reads_as_in_front
}

pub(crate) fn is_window_visible(cx: &App) -> bool {
    looks(cx).is_window_visible
}

/// Whether the tabs shown in the workspace window read their files: not while it is covered or
/// minimized, unless a shot or a script drives it unseen. Yes before anything is told of it.
pub(crate) fn reads_shown_tabs(cx: &App) -> bool {
    cx.try_global::<WindowLooks>()
        .is_none_or(|looks| looks.is_window_visible || looks.always_reads_as_in_front)
}

/// The Settings window's word that it came to the front or left it: leaving
/// the app from there changes nothing the workspace window is told of.
pub(crate) fn settings_came_or_left(cx: &mut App) {
    cx.defer(|cx| {
        with_open_workspace(cx, Workspace::follow_looks);
    });
}

fn send_seen_worktree(host: Option<&str>, worktree: Option<WorktreeId>, cx: &App) {
    let Some(client) = Hosts::client(host, cx) else {
        return;
    };
    let sent = client.set_seen_worktree(worktree.map(|it| it.to_path_buf()));
    log_failure("telling a host which worktree is looked at", sent, cx);
}
