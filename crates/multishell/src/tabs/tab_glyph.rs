//! What a tab draws before its title: its pane's mark with its state, or a file's icon with its
//! change.

use gpui::{AnyElement, Context, Hsla, Role, div, prelude::*, px};
use multishell_core::model::tabs::TerminalTab;
use multishell_daemon::SessionState;
use multishell_ui::components::corner_badge::{CornerBadgeLayout, with_corner_badge};
use multishell_ui::components::icon_glyph::icon_glyph;
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{GLYPH_BUTTON_CORNER_RADIUS, Metrics};
use multishell_ui::theme::{InterfaceSection, Theme};

use super::drawn_group::StripTab;
use super::strip_content::TabContent;
use super::tab_area::TabArea;
use super::tab_strip::element_id;
use crate::agents::{PaneMark, pane_mark};
use crate::files::change_color_key;
use crate::session_state_dot::session_state_dot;
use crate::spoken::state_name;
use crate::words::t;

/// How far the clear target reaches past the glyph where no badge does.
const CLEAR_TARGET_MARGIN: f32 = 2.0;

/// What a tab's glyph is drawn in, and what it sits on, which its badge is ringed in.
pub(super) struct TabGlyphColors {
    pub(super) glyph: Hsla,
    pub(super) ring: Hsla,
    pub(super) wash: Option<Hsla>,
}

/// A split tab's own symbol, its panes being more than one, gives way to the
/// mark of an agent in the focused pane.
fn shows_split_symbol(mark: PaneMark<'_>, tab: &TerminalTab) -> bool {
    !matches!(mark, PaneMark::Agent(_)) && !tab.root.is_leaf()
}

/// What a tab draws before its title.
pub(super) fn tab_glyph(
    tab: &StripTab,
    content: &TabContent,
    colors: TabGlyphColors,
    theme: &Theme,
    metrics: Metrics,
    cx: &mut Context<TabArea>,
) -> AnyElement {
    let icon = match tab {
        StripTab::Terminal(terminal) => {
            let mark = PaneMark::of(content.agent.as_deref(), content.is_action);
            let terminal = terminal.clone();
            return state_glyph(terminal, content.state, mark, colors, theme, metrics, cx);
        }
        StripTab::File { .. } => Icon::DocumentText,
        StripTab::AllChanges { .. } => Icon::PlusMinus,
    };
    let side = metrics.pane_glyph_size();
    let layout = CornerBadgeLayout::on_glyph(side, theme.state_dot_scale());
    let badge = content.change.map(|change| {
        let key = change_color_key(change);
        div()
            .size(px(layout.diameter))
            .rounded_full()
            .bg(theme.interface_color(key, InterfaceSection::Git))
            .into_any_element()
    });
    let mark = icon_glyph(icon, side, colors.glyph);
    with_corner_badge(mark, badge, layout, colors.ring, colors.wash).into_any_element()
}

/// The focused pane's mark or the split symbol, its state badged on the corner;
/// while there is a state it is a button that clears it.
fn state_glyph(
    tab: TerminalTab,
    state: Option<SessionState>,
    mark: PaneMark<'_>,
    colors: TabGlyphColors,
    theme: &Theme,
    metrics: Metrics,
    cx: &mut Context<TabArea>,
) -> AnyElement {
    let size = metrics.pane_glyph_size();
    let layout = CornerBadgeLayout::on_glyph(size, theme.state_dot_scale());
    let badge = state.map(|state| session_state_dot(state, layout.diameter, theme));
    let mark = if shows_split_symbol(mark, &tab) {
        icon_glyph(Icon::SplitRight, size, colors.glyph).into_any_element()
    } else {
        pane_mark(mark, size, colors.glyph, theme)
    };
    let badged = with_corner_badge(mark, badge, layout, colors.ring, colors.wash);
    if state.is_none() {
        return badged.into_any_element();
    }
    let reach = clear_target_reach(layout);
    div()
        .id(element_id("tab-state", tab.id.uuid()))
        .debug_selector(|| "tab-state".to_owned())
        .flex_none()
        .pt(px(reach.top))
        .pl(px(reach.left))
        .pb(px(reach.bottom))
        .pr(px(reach.right))
        .mt(px(-reach.top))
        .ml(px(-reach.left))
        .mb(px(-reach.bottom))
        .mr(px(-reach.right))
        .child(badged)
        .role(Role::Button)
        .aria_label(t!("tab-state-clear-status", state = state_name(state)))
        .with_tooltip(t!("tab-state-click-to-clear", state = state_name(state)))
        .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
        .on_click(cx.listener(move |area, _, _, cx| {
            cx.stop_propagation();
            area.clear_state(&tab, cx);
        }))
        .into_any_element()
}

/// The clear target's reach past each side of the glyph, so the whole badge
/// takes the click.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ClearTargetReach {
    top: f32,
    left: f32,
    bottom: f32,
    right: f32,
}

fn clear_target_reach(badge: CornerBadgeLayout) -> ClearTargetReach {
    ClearTargetReach {
        top: CLEAR_TARGET_MARGIN,
        left: CLEAR_TARGET_MARGIN,
        bottom: badge.overhang_bottom.max(CLEAR_TARGET_MARGIN),
        right: badge.overhang_right.max(CLEAR_TARGET_MARGIN),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_core::model::worktree::WorktreeId;
    use multishell_core::shared::layout::SplitAxis;

    use super::*;

    #[test]
    fn a_split_tab_has_its_own_symbol_only_with_no_agent_in_its_focused_pane() {
        let (_folder, mut store) = crate::workspace_state::empty_store_for_test();
        let project = Path::new("/repos/demo");
        crate::workspace_state::add_project_for_test(&mut store, project, None, &[]);
        let whole = store
            .open_tab(&WorktreeId::new(project), None, None)
            .unwrap();
        store.split_focused_pane(whole.id, SplitAxis::Horizontal);
        let split = store.workspace().tab(whole.id).unwrap();

        assert!(!shows_split_symbol(PaneMark::Shell, &whole));
        assert!(!shows_split_symbol(PaneMark::Action, &whole));
        assert!(shows_split_symbol(PaneMark::Shell, split));
        assert!(shows_split_symbol(PaneMark::Action, split));
        assert!(!shows_split_symbol(PaneMark::Agent("claude"), split));
    }

    #[test]
    fn the_clear_target_reaches_as_far_as_the_badge_and_two_points_elsewhere() {
        let badge = CornerBadgeLayout::on_glyph(15.0, 1.3);
        let reach = clear_target_reach(badge);
        assert_eq!((reach.top, reach.left), (2.0, 2.0));
        assert_eq!(reach.bottom, badge.overhang_bottom);
        assert_eq!(reach.right, badge.overhang_right);
        let tiny = CornerBadgeLayout {
            overhang_right: 1.0,
            overhang_bottom: 0.5,
            ..badge
        };
        let reach = clear_target_reach(tiny);
        assert_eq!((reach.bottom, reach.right), (2.0, 2.0));
    }
}
