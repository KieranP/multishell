//! The column at the end of a services page's rows: an item's checkbox, or the
//! mark of one sent. See docs/design/services/send-feedback.md.

use gpui::{App, Div, Role, SharedString, Stateful, Window, div, prelude::*, px};
use multishell_core::model::worktree::WorktreeId;
use multishell_services::CiRunStatus;
use multishell_ui::components::check_box::{CheckBoxGround, CheckBoxState, check_box};
use multishell_ui::components::icon_glyph::icon_glyph;
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::Metrics;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection};

use super::page_parts::PanelLook;
use crate::handoff::choices::{ItemChoices, ItemState, SendableItem};
use crate::handoff::worktree_choices::{change_choices, choices_of};
use crate::run_request::draws_as_front_window;
use crate::services::ci_run_color;
use crate::words::t;

/// How far over a row's glyph a sent mark is.
const SENT_MARK_GROWTH: f32 = 2.0;
/// The paper plane's share of its disc.
const PLANE_SHARE: f32 = 0.56;

/// What every slot of a page is drawn from.
pub(super) struct HandoffSlots<'a> {
    worktree: &'a WorktreeId,
    pub(super) choices: ItemChoices,
    pub(super) look: PanelLook<'a>,
    is_window_active: bool,
}

impl<'a> HandoffSlots<'a> {
    pub(super) fn new(
        worktree: &'a WorktreeId,
        look: PanelLook<'a>,
        window: &Window,
        cx: &App,
    ) -> HandoffSlots<'a> {
        HandoffSlots {
            worktree,
            choices: choices_of(worktree, cx),
            look,
            is_window_active: draws_as_front_window(window),
        }
    }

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
            .w(px(slot_width(self.look.metrics)))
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
        let ground = CheckBoxGround {
            is_dark: self.look.theme.is_dark(),
            is_window_active: self.is_window_active,
        };
        let side = slot_width(self.look.metrics);
        check_box(id, label, state, side, ground)
            .debug_selector(move || format!("{} {}", id.0, id.1))
    }

    /// A paper plane on a disc. A click turns it back into a checked box.
    fn sent_mark(&self, id: (&'static str, usize), agent_name: String) -> Stateful<Div> {
        let side = self.look.metrics.service_page_row_glyph_size() + SENT_MARK_GROWTH;
        let (key, section) = ci_run_color(CiRunStatus::Passed, InterfaceSection::FilesPanel);
        let words = t!("handoff-sent-to", agent = agent_name);
        let plane = self.look.color(InterfaceColorKey::Background);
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
            .bg(self.look.theme.interface_color(key, section))
            .child(icon_glyph(Icon::PaperPlane, side * PLANE_SHARE, plane))
            .reached_by_tab_alone(side / 2.0)
    }
}

/// A row that does something at a click beside its slot, not around it: a click on the checkbox
/// does only the checkbox's, and a screen reader meets both.
pub(super) fn beside_slot(row: Stateful<Div>, slot: Option<Div>) -> Div {
    div()
        .flex()
        .flex_row()
        .child(row.flex_1().min_w_0())
        .children(slot)
}

/// The trailing column of a services page's checkboxes and sent marks.
fn slot_width(metrics: Metrics) -> f32 {
    metrics.badge() + 6.0
}
