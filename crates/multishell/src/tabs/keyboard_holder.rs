//! Which pane or tab of a worktree has the keyboard, and how it is handed over.

use gpui::{App, Context, FocusHandle, Focusable, Window};
use multishell_core::model::tabs::TabId;
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::PaneId;
use multishell_ui::components::tab_stepping::is_keyboard_free;

use super::tab_area::TabArea;
use crate::workspace_state::saved_workspace;

/// The focused group's shown tab's focused pane, or that tab where it has none.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum KeyboardHolder {
    Pane(PaneId),
    Tab(TabId),
}

impl TabArea {
    /// The pane or tab in front has the keyboard now, whatever had it. One just
    /// opened has no view yet, so the next draw passes it on.
    pub(crate) fn take_keyboard(&mut self, window: &mut Window, cx: &mut Context<TabArea>) {
        self.hand_keyboard_to_active_pane(window, cx);
        if self.keyboard_holder.is_none() {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    pub(super) fn hand_keyboard_to_active_pane(
        &mut self,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) {
        self.keyboard_holder = None;
        self.focus_active_pane(window, cx);
    }

    /// Covered, its pane is neither seen nor typed in. Drawn again, it takes
    /// the keyboard back where nothing else has it.
    pub(crate) fn give_up_keyboard(&mut self, window: &mut Window, cx: &mut Context<TabArea>) {
        if self.focus_handle.contains_focused(window, cx) {
            window.blur(cx);
        }
        self.keyboard_holder = None;
    }

    /// The active pane takes the keyboard once it changes, so a split, a
    /// close or a helper's request moves it, while it stays in this area.
    pub(super) fn follow_active_pane(&mut self, window: &mut Window, cx: &mut Context<TabArea>) {
        let holder = self.keyboard_holder_now(cx);
        if holder == self.keyboard_holder || self.rename.is_some() {
            return;
        }
        // A drawn alert keeps the keyboard and hands it on to this once answered.
        let gets_keyboard = self.focus_handle.contains_focused(window, cx)
            || is_keyboard_free(window, cx)
            || window.has_active_prompt();
        if gets_keyboard {
            self.focus_active_pane(window, cx);
        }
    }

    fn keyboard_holder_now(&self, cx: &App) -> Option<KeyboardHolder> {
        let workspace = saved_workspace(cx)?;
        if let Some(pane) = active_pane(workspace, &self.worktree) {
            return Some(KeyboardHolder::Pane(pane));
        }
        let shown = workspace.focused_group(&self.worktree)?.shown_tab_id?;
        Some(KeyboardHolder::Tab(shown))
    }

    fn focus_active_pane(&mut self, window: &mut Window, cx: &mut Context<TabArea>) {
        let holder = self.keyboard_holder_now(cx);
        let handle = match holder.and_then(|holder| self.handle_of(holder, cx)) {
            Some(handle) => handle,
            None if matches!(holder, Some(KeyboardHolder::Pane(_))) => return,
            None => self.focus_handle.clone(),
        };
        // A file tab's find field opened with it keeps the keyboard.
        if !handle.contains_focused(window, cx) {
            window.focus(&handle, cx);
        }
        self.keyboard_holder = holder;
    }

    fn handle_of(&self, holder: KeyboardHolder, cx: &App) -> Option<FocusHandle> {
        match holder {
            KeyboardHolder::Pane(id) => {
                let pane = self.panes.read(cx).pane(id)?;
                Some(pane.focus_handle(cx))
            }
            KeyboardHolder::Tab(id) => Some(self.file_view(id)?.focus_handle(cx)),
        }
    }
}

impl Focusable for TabArea {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.keyboard_holder_now(cx)
            .and_then(|holder| self.handle_of(holder, cx))
            .unwrap_or_else(|| self.focus_handle.clone())
    }
}

/// The focused group's shown tab's focused pane: the one the keyboard is in.
pub(super) fn active_pane(workspace: &SavedWorkspace, worktree: &WorktreeId) -> Option<PaneId> {
    workspace
        .active_tab(worktree)
        .map(|tab| tab.focused_session_id)
}
