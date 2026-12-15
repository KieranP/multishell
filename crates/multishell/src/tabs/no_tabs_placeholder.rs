//! A worktree with no tab: its symbol, its name, a caption, and a button for a
//! shell and for each agent. See Docs/design/tabs-and-groups/tab-strip.md.

use gpui::{
    Context, Div, FontWeight, IntoElement, SharedString, Stateful, Window, div, prelude::*, px, svg,
};
use multishell_core::model::worktree::WorktreeId;

use super::tab_area::TabArea;
use crate::agent_launch::{new_agent_tab_label, new_tab_agents_of, open_agent_tab};
use crate::agents::{MarkLight, lit_pane_mark};
use crate::appearance::Appearance;
use crate::components::block_button::{BUTTON_TEXT_SIZE, BlockButtonColors, block_button};
use crate::icons::{Icon, TERMINAL_ASPECT_RATIO};
use crate::metrics::PLACEHOLDER_FOOTER_GAP;
use crate::text_width::{TextFace, line_width_in};
use crate::theme::{InterfaceColorKey, InterfaceSection};
use crate::words::t;
use crate::workspace_state::saved_workspace;
use crate::worktrees::display_name;

// The placeholder's sizes are fixed, not the UI font's.
const SYMBOL_SIZE: f32 = 40.0;
const SYMBOL_GAP: f32 = 20.0;
const TITLE_SIZE: f32 = 18.0;
const CAPTION_GAP: f32 = 6.0;
const CAPTION_SIZE: f32 = 13.0;
const CAPTION_MAX_WIDTH: f32 = 380.0;
const BUTTON_GAP: f32 = 8.0;
/// About three buttons a line, a little wider than the caption above.
const BUTTONS_MAX_WIDTH: f32 = 520.0;
const PADDING: f32 = 48.0;
const WORD_JOINER: char = '\u{2060}';

/// `name` kept to one line of wrapping text where `fits` says one holds it;
/// a wider one breaks at its slashes and hyphens, not between two letters.
fn wrapping_name(name: &str, fits: impl Fn(&str) -> bool) -> String {
    if !fits(name) {
        return name.to_owned();
    }
    name.chars()
        .flat_map(|it| [Some(it), matches!(it, '/' | '-').then_some(WORD_JOINER)])
        .flatten()
        .collect()
}

fn caption(offers_agents: bool) -> String {
    if offers_agents {
        t!("empty-no-terminals-detail")
    } else {
        t!("empty-no-terminals-shell-detail")
    }
}

/// `width` is the tab area's, which the title wraps in.
pub(super) fn render(
    worktree: &WorktreeId,
    width: f32,
    window: &Window,
    cx: &mut Context<TabArea>,
) -> impl IntoElement + use<> {
    let appearance = cx.global::<Appearance>();
    let theme = appearance.theme;
    let width_of = line_width_in(window, appearance.ui_font_family.clone());
    let fits = |name: &str| {
        let face = TextFace::Interface(FontWeight::SEMIBOLD);
        width_of(name, face, TITLE_SIZE) <= width - 2.0 * PADDING
    };
    let name = saved_workspace(cx)
        .and_then(|workspace| Some(display_name(workspace, workspace.worktree(worktree)?)))
        .unwrap_or_default();
    let title = t!("empty-no-terminals", name = wrapping_name(&name, fits));
    let agents = new_tab_agents_of(worktree, cx);
    let caption = caption(!agents.is_empty());

    let color = |key| theme.interface_color(key, InterfaceSection::Detail);
    let resting = color(InterfaceColorKey::TextSecondary);
    let lit = color(InterfaceColorKey::Text);
    let colors = BlockButtonColors {
        background: color(InterfaceColorKey::BlockBackground),
        border: color(InterfaceColorKey::Border),
        text: resting,
        hovered_text: lit,
    };
    let button = |id: SharedString, label: String, agent: Option<&str>| -> Stateful<Div> {
        let light = MarkLight {
            group: id.clone(),
            color: lit,
        };
        let mark = lit_pane_mark(agent, BUTTON_TEXT_SIZE, resting, Some(light), theme);
        let selector = id.to_string();
        block_button(id, label, Some(mark), colors).debug_selector(move || selector)
    };
    let shell_button = button("new-shell-tab".into(), t!("menu-new-shell-tab"), None)
        .on_click(cx.listener(|area, _, _, cx| area.open_tab(None, cx)));
    let agent_buttons: Vec<_> = agents
        .into_iter()
        .map(|agent| {
            let id = SharedString::from(format!("new-agent-tab-{agent}"));
            let worktree = worktree.clone();
            button(id, new_agent_tab_label(&agent), Some(&agent)).on_click(move |_, _, cx| {
                open_agent_tab(&worktree, None, &agent, None, cx);
            })
        })
        .collect();

    div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .p(px(PADDING))
        .bg(color(InterfaceColorKey::Background))
        .child(
            svg()
                .path(Icon::Terminal.path())
                .flex_none()
                .w(px(SYMBOL_SIZE * TERMINAL_ASPECT_RATIO))
                .h(px(SYMBOL_SIZE))
                .text_color(color(InterfaceColorKey::TextTertiary)),
        )
        .child(
            div()
                .mt(px(SYMBOL_GAP))
                .max_w_full()
                .text_center()
                .text_size(px(TITLE_SIZE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(lit)
                .child(SharedString::from(title)),
        )
        .child(
            div()
                .mt(px(CAPTION_GAP))
                .max_w(px(CAPTION_MAX_WIDTH))
                .text_center()
                .text_size(px(CAPTION_SIZE))
                .text_color(resting)
                .child(SharedString::from(caption)),
        )
        .child(
            div()
                .mt(px(PLACEHOLDER_FOOTER_GAP))
                .w_full()
                .max_w(px(BUTTONS_MAX_WIDTH))
                .flex()
                .flex_row()
                .flex_wrap()
                .justify_center()
                .gap(px(BUTTON_GAP))
                .child(shell_button)
                .children(agent_buttons),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_fits_a_line_is_kept_whole_and_a_wider_one_may_break() {
        assert_eq!(
            wrapping_name("fix/login-v2", |_| true),
            "fix/\u{2060}login-\u{2060}v2"
        );
        assert_eq!(wrapping_name("fix/login-v2", |_| false), "fix/login-v2");
    }

    #[test]
    fn the_caption_speaks_of_agents_only_where_one_is_offered() {
        assert_eq!(
            caption(true),
            "Open a shell, or start an agent in this worktree."
        );
        assert_eq!(caption(false), "Open a shell in this worktree.");
    }
}
