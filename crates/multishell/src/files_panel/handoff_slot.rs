//! The column at the end of a services page's rows: an item's checkbox, or the
//! mark of one sent. See Docs/design/services/send-feedback.md.

use gpui::{Div, Role, SharedString, Stateful, div, prelude::*, px, svg};
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::CiRunStatus;

use crate::components::check_box::{CheckBoxColors, CheckBoxState, check_box};
use crate::components::tooltip::WithTooltip;
use crate::handoff::choices::{ItemChoices, ItemState, SendableItem};
use crate::handoff::worktree_choices::change_choices;
use crate::icons::Icon;
use crate::metrics::Metrics;
use crate::services::ci_run_color;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;

/// How far over a row's glyph a sent mark is.
const SENT_MARK_GROWTH: f32 = 2.0;
/// The paper plane's share of its disc.
const PLANE_SHARE: f32 = 0.56;

/// What every slot of a page is drawn from.
pub(super) struct HandoffSlots<'a> {
    pub(super) worktree: &'a WorktreeId,
    pub(super) choices: ItemChoices,
    pub(super) theme: &'a Theme,
    pub(super) metrics: Metrics,
}

impl HandoffSlots<'_> {
    /// Empty for a row with nothing to send, which holds the column.
    pub(super) fn of_row(
        &self,
        id: (&'static str, usize),
        item: Option<SendableItem>,
        name: &str,
    ) -> Div {
        let control = item.map(|item| {
            let control = match self.choices.state_of(&item) {
                ItemState::SentTo(agent_name) => self.sent_mark(id, agent_name),
                ItemState::Checked => self.item_box(id, name, CheckBoxState::Checked),
                ItemState::Unchecked => self.item_box(id, name, CheckBoxState::Unchecked),
            };
            let worktree = self.worktree.clone();
            control.on_click(move |_, _, cx| {
                change_choices(&worktree, cx, |choices| choices.toggle(&item));
            })
        });
        self.slot().children(control)
    }

    /// The one over a list, gone once everything in it was sent.
    pub(super) fn of_list(
        &self,
        id: (&'static str, usize),
        items: Vec<SendableItem>,
        label: String,
    ) -> Option<Div> {
        let state = self.choices.group_state(&items)?;
        let worktree = self.worktree.clone();
        let control = self
            .labelled_box(id, label, state)
            .on_click(move |_, _, cx| {
                change_choices(&worktree, cx, |choices| choices.toggle_group(&items));
            });
        Some(self.slot().child(control))
    }

    fn slot(&self) -> Div {
        div()
            .flex_none()
            .flex()
            .justify_end()
            .w(px(self.metrics.handoff_slot_width()))
    }

    fn item_box(
        &self,
        id: (&'static str, usize),
        name: &str,
        state: CheckBoxState,
    ) -> Stateful<Div> {
        self.labelled_box(id, t!("handoff-send-item", name = name), state)
    }

    fn labelled_box(
        &self,
        id: (&'static str, usize),
        label: String,
        state: CheckBoxState,
    ) -> Stateful<Div> {
        let color = |key| {
            self.theme
                .interface_color(key, InterfaceSection::FilesPanel)
        };
        let colors = CheckBoxColors {
            fill: color(InterfaceColorKey::Fill),
            border: color(InterfaceColorKey::TextTertiary),
            checked_fill: color(InterfaceColorKey::Accent),
            mark: color(InterfaceColorKey::Background),
        };
        let side = self.metrics.handoff_slot_width();
        check_box(id, label, state, side, colors)
            .debug_selector(move || format!("{} {}", id.0, id.1))
    }

    /// A paper plane on a disc. A click turns it back into a checked box.
    fn sent_mark(&self, id: (&'static str, usize), agent_name: String) -> Stateful<Div> {
        let side = self.metrics.service_page_row_glyph_size() + SENT_MARK_GROWTH;
        let (key, section) = ci_run_color(CiRunStatus::Passed);
        let words = t!("handoff-sent-to", agent = agent_name);
        let plane = self
            .theme
            .interface_color(InterfaceColorKey::Background, InterfaceSection::FilesPanel);
        div()
            .id(id)
            .debug_selector(move || format!("{} {}", id.0, id.1))
            .role(Role::Button)
            .aria_label(SharedString::from(words.clone()))
            .aria_description(SharedString::from(t!("handoff-send-again-hint")))
            .with_tooltip(words)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(side))
            .rounded_full()
            .bg(self.theme.interface_color(key, section))
            .child(
                svg()
                    .path(Icon::PaperPlane.path())
                    .size(px(side * PLANE_SHARE))
                    .text_color(plane),
            )
    }
}
