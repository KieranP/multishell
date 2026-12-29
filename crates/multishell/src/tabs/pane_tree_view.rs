//! A terminal tab's panes, split as its tree says, the one with the keyboard told apart.

use gpui::{AnyElement, Context, ElementId, Hsla, IntoElement, div, prelude::*, px};
use multishell_core::model::tabs::{PaneNode, TabId, weights_of};
use multishell_core::shared::id::PaneId;
use multishell_core::shared::layout::{SplitAxis, split_sizes};
use multishell_ui::appearance::Appearance;
use multishell_ui::components::split_divider::SplitDividerLook;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, TerminalColorKey};

use super::drawn_group::DrawnGroup;
use super::keyboard_holder::active_pane;
use super::split_drag::SplitIdentity;
use super::split_math::{SPLIT_DIVIDER_THICKNESS, SPLIT_LINE_THICKNESS};
use super::tab_area::TabArea;
use crate::terminal::FocusMarks;
use crate::workspace_state::saved_workspace;

/// How a pane tree marks the pane the keyboard is in.
#[derive(Clone, Copy)]
pub(super) struct PaneLook {
    active: Option<PaneId>,
    shows_ring: bool,
    ring: Option<Hsla>,
    inactive_opacity: f32,
    pub(super) background: Hsla,
    pub(super) divider: SplitDividerLook,
}

impl TabArea {
    pub(super) fn pane_look(&self, groups: &[DrawnGroup], cx: &Context<TabArea>) -> PaneLook {
        let theme = cx.global::<Appearance>().theme;
        let color = |key| theme.interface_color(key, InterfaceSection::TerminalTab);
        let active = saved_workspace(cx).and_then(|it| active_pane(it, &self.worktree));
        let is_split = groups
            .iter()
            .find(|group| group.is_focused)
            .and_then(DrawnGroup::shown_terminal_tab)
            .is_some_and(|tab| !tab.root.is_leaf());
        PaneLook {
            active,
            shows_ring: shows_focus_ring(is_split, groups.len()),
            ring: theme
                .optional_terminal_rgb(TerminalColorKey::FocusRing)
                .map(Hsla::from),
            inactive_opacity: theme.inactive_pane_opacity(),
            background: theme.terminal_background(),
            divider: SplitDividerLook {
                thickness: SPLIT_DIVIDER_THICKNESS,
                line_thickness: SPLIT_LINE_THICKNESS,
                fill: color(InterfaceColorKey::Divider),
                line: color(InterfaceColorKey::Border),
            },
        }
    }

    pub(super) fn pane_node(
        &self,
        node: &PaneNode,
        tab: TabId,
        path: Vec<usize>,
        look: PaneLook,
        cx: &mut Context<TabArea>,
    ) -> AnyElement {
        let (axis, sides) = match node {
            PaneNode::Terminal(id) => return self.pane(*id, look, cx),
            PaneNode::Split { axis, sides } => (*axis, sides),
        };
        let saved = weights_of(sides);
        let identity = SplitIdentity::of_panes(tab, path.clone(), axis, sides);
        let weights = self.weights_shown(&identity, &saved);
        // Flex leaves the rest of the length empty where what grows sums to under 1.
        let shares = split_sizes(&weights, 1.0);
        let mut split = div()
            .flex()
            .size_full()
            .when(axis == SplitAxis::Horizontal, |split| split.flex_row())
            .when(axis == SplitAxis::Vertical, |split| split.flex_col())
            .on_drag_move(self.divider_mover(identity.clone(), saved.clone(), cx));
        for (index, (side, share)) in sides.iter().zip(shares).enumerate() {
            if index > 0 {
                let name = format!("pane-divider-{tab}-{path:?}-{index}");
                let id = ElementId::Name(name.into());
                let divider = self
                    .divider(id, &identity, index - 1, &saved, look, cx)
                    .debug_selector(move || format!("pane-divider {index}"));
                split = split.child(divider);
            }
            let mut side_path = path.clone();
            side_path.push(index);
            split = split.child(
                div()
                    .flex_basis(px(0.0))
                    .flex_grow(share as f32)
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.pane_node(&side.pane, tab, side_path, look, cx)),
            );
        }
        split.into_any_element()
    }

    /// A terminal faded unless the keyboard is in it, and ringed where the
    /// ring tells it apart.
    fn pane(&self, id: PaneId, look: PaneLook, cx: &mut Context<TabArea>) -> AnyElement {
        let Some(pane) = self.panes.read(cx).pane(id).cloned() else {
            return div().into_any_element();
        };
        let is_active = look.active == Some(id);
        let fades = !is_active && look.inactive_opacity < 1.0;
        let marks = FocusMarks {
            fade: fades.then(|| look.background.opacity(1.0 - look.inactive_opacity)),
            ring: look.ring.filter(|_| is_active && look.shows_ring),
        };
        pane.update(cx, |pane, _| pane.set_focus_marks(marks));
        pane.into_any_element()
    }
}

/// The ring marks the focused pane only where there is another to tell it from.
fn shows_focus_ring(is_split: bool, group_count: usize) -> bool {
    is_split || group_count > 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_shows_for_a_split_tab_or_beside_another_group() {
        assert!(!shows_focus_ring(false, 1));
        assert!(shows_focus_ring(true, 1));
        assert!(shows_focus_ring(false, 2));
    }
}
