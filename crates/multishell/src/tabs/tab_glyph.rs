//! What a tab draws before its title: its pane's mark with its state, or a file's icon with its
//! change.

use gpui::{AnyElement, Context, Hsla, Role, Svg, div, prelude::*, px, svg};
use multishell_core::model::tabs::TerminalTab;
use multishell_daemon::SessionState;
use multishell_ui::components::corner_badge::{CornerBadgeLayout, with_corner_badge};
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::state_dot::state_dot;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{GLYPH_BUTTON_CORNER_RADIUS, Metrics};
use multishell_ui::theme::{InterfaceSection, Theme};

use super::strip_content::TabContent;
use super::tab_area::{StripTab, TabArea};
use super::tab_state::{clear_target_reach, dot_color_key, dot_kind};
use super::tab_strip::element_id;
use crate::agents::{PaneMark, pane_mark};
use crate::files::change_color_key;
use crate::spoken::state_name;
use crate::words::t;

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
    let mark = glyph(icon, side, colors.glyph);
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
    let badge = state.map(|state| {
        let color = theme.interface_color(dot_color_key(state), InterfaceSection::States);
        state_dot(dot_kind(state), color, layout.diameter)
    });
    let mark = if shows_split_symbol(mark, &tab) {
        glyph(Icon::SplitRight, size, colors.glyph).into_any_element()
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

/// A glyph `size` tall.
pub(super) fn glyph(icon: Icon, size: f32, color: Hsla) -> Svg {
    svg()
        .path(icon.path())
        .flex_none()
        .w(px(size * icon.aspect_ratio()))
        .h(px(size))
        .text_color(color)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_core::model::project::ProjectId;
    use multishell_core::model::worktree::{Worktree, WorktreeId};
    use multishell_core::shared::layout::SplitAxis;
    use multishell_core::store::{StateFile, WorkspaceStore};

    use super::*;

    #[test]
    fn a_split_tab_has_its_own_symbol_only_with_no_agent_in_its_focused_pane() {
        let folder = tempfile::tempdir().unwrap();
        let state = folder.path().join("state.json");
        let (mut store, _) = WorkspaceStore::restored_from(StateFile::new(state));
        let project = Path::new("/repos/demo");
        store.add_project(project, None);
        let main = Worktree::new(project, ProjectId::new(project), "main".to_owned());
        store.replace_worktrees(vec![main], &ProjectId::new(project), &Default::default());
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
}
