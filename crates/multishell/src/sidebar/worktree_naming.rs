//! The name field a worktree's Rename opens in place of its row's names.
//! See docs/design/worktrees/sidebar.md.

use gpui::{Context, Entity, Focusable, Subscription, Window, prelude::*};
use multishell_core::model::worktree::WorktreeId;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::text_field::{TextField, TextFieldEvent, recolor_with_theme};

use super::{Sidebar, field_colors};
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees;

/// The row whose names a field stands in for.
pub(super) struct WorktreeNaming {
    pub(super) worktree: WorktreeId,
    pub(super) field: Entity<TextField>,
    _heard: [Subscription; 2],
}

impl Sidebar {
    /// The row's names swap for a field holding its custom name, empty for none.
    /// Another view's menu may ask it of a row out of sight.
    pub(super) fn begin_naming(
        &mut self,
        id: &WorktreeId,
        window: &mut Window,
        cx: &mut Context<Sidebar>,
    ) {
        self.reveal(id, cx);
        let initial = saved_workspace(cx)
            .and_then(|workspace| workspace.custom_worktree_names.get(id).cloned())
            .unwrap_or_default();
        let colors = field_colors(cx.global::<Appearance>().theme);
        let field = cx.new(|cx| {
            TextField::new(colors, window, cx)
                .with_text(&initial)
                .with_placeholder(t!("sidebar-name-prompt").into())
                .commits_when_left()
        });
        window.focus(&field.focus_handle(cx), cx);
        let worktree = id.clone();
        let events = cx.subscribe_in(&field, window, move |sidebar, _, event, _, cx| {
            sidebar.end_naming(&worktree, event, cx);
        });
        let theme_changes = recolor_with_theme(&field, field_colors, cx);
        worktrees::set_name_field_open(Some(id), cx);
        self.naming = Some(WorktreeNaming {
            worktree: id.clone(),
            field,
            _heard: [events, theme_changes],
        });
        cx.notify();
    }

    /// Its row's open name field goes unsaved, or it would write its text over a name
    /// given meanwhile as it loses the keyboard. Another row's stays.
    pub(crate) fn close_name_field_of(&mut self, id: &WorktreeId, cx: &mut Context<Sidebar>) {
        if self.worktree_being_named() == Some(id) {
            self.naming = None;
            worktrees::set_name_field_open(None, cx);
            cx.notify();
        }
    }

    /// The name field's Escape, where one is open.
    pub(crate) fn cancel_naming(&mut self, cx: &mut Context<Sidebar>) {
        if let Some(id) = self.worktree_being_named().cloned() {
            self.end_naming(&id, &TextFieldEvent::Cancel, cx);
        }
    }

    /// An empty name clears the custom one. Ignored once the edit has ended,
    /// so the blur an Escape causes does not commit what it threw away.
    fn end_naming(&mut self, id: &WorktreeId, event: &TextFieldEvent, cx: &mut Context<Sidebar>) {
        if matches!(event, TextFieldEvent::Changed(_))
            || self.naming.as_ref().map(|it| &it.worktree) != Some(id)
        {
            return;
        }
        self.naming = None;
        worktrees::set_name_field_open(None, cx);
        if let TextFieldEvent::Commit(name) = event {
            change(cx, |store| store.set_custom_name(id, Some(name)));
        }
        cx.notify();
    }
}
