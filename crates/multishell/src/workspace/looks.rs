//! Which pane and worktree the user is looking at, as the notifications, the git reads and the
//! daemons are told.

use std::collections::HashSet;

use gpui::{App, Context, Window, prelude::*};
use multishell_core::model::tabs::TabRef;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::PaneId;

use super::{Workspace, workspace_window, worktree_in_view};
use crate::app::log_error;
use crate::hosts::Hosts;
use crate::workspace_state::saved_workspace;
use crate::{git_state, notifications};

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
            .filter(|_| notifications::is_looked_at(cx))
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
            .filter_map(|tab| match tab {
                TabRef::Terminal(tab) => Some(tab.session_ids()),
                TabRef::AllChanges(_) | TabRef::File(_) => None,
            })
            .flatten()
            .collect();
        self.panes
            .update(cx, |panes, cx| panes.tell_visible(&visible, cx));
    }

    /// Tells a host which of its worktrees is looked at, as it changes, so
    /// the worktree's own Done clears as a pane's does.
    fn update_seen_worktree(&mut self, cx: &App) {
        let in_view = worktree_in_view(cx).filter(|_| notifications::is_looked_at(cx));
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

/// The app is in front whichever of its windows has the keyboard; this one is
/// looked at while it is, unless wholly covered or minimized.
pub(super) fn tell_looks(window: &Window, cx: &mut App) {
    let (is_app_in_front, is_visible) = (cx.active_window().is_some(), window.is_visible());
    notifications::set_window_looked_at(is_app_in_front && is_visible, cx);
    git_state::set_window_looks(is_app_in_front, is_visible, cx);
}

/// The Settings window's word that it came to the front or left it: leaving
/// the app from there changes nothing the workspace window is told of.
pub(crate) fn settings_came_or_left(cx: &mut App) {
    cx.defer(|cx| {
        if let Some(handle) = workspace_window(cx) {
            let _closed = handle.update(cx, Workspace::follow_looks);
        }
    });
}

fn send_seen_worktree(host: Option<&str>, worktree: Option<WorktreeId>, cx: &App) {
    let Some(client) = Hosts::client(host, cx) else {
        return;
    };
    let sent = client.set_seen_worktree(worktree.map(|it| it.to_path_buf()));
    cx.background_spawn(async move {
        if let Err(error) = sent.await {
            log_error("telling a host which worktree is looked at", &error);
        }
    })
    .detach();
}
