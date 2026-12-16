//! A worktree with no tab: its symbol, its name, a caption, and a button for a
//! shell and for each agent. See Docs/design/tabs-and-groups/tab-strip.md.

use gpui::{
    Context, Div, FontWeight, IntoElement, SharedString, Stateful, Window, div, prelude::*, px,
};
use multishell_core::model::worktree::WorktreeId;

use super::tab_area::TabArea;
use crate::agent_launch::{new_agent_tab_label, new_tab_agents_of};
use crate::agents::{MarkLight, PaneMark, lit_pane_mark};
use crate::appearance::Appearance;
use crate::components::block_button::{BUTTON_TEXT_SIZE, block_button};
use crate::components::placeholder::{
    PADDING, TITLE_SIZE, placeholder, placeholder_button_colors, placeholder_symbol,
};
use crate::icons::{Icon, TERMINAL_ASPECT_RATIO};
use crate::metrics::PLACEHOLDER_FOOTER_GAP;
use crate::text_width::{TextFace, line_width_in};
use crate::words::t;
use crate::workspace_state::saved_workspace;
use crate::worktrees::display_name;

const BUTTON_GAP: f32 = 8.0;
/// About three buttons a line, a little wider than the caption above.
const BUTTONS_MAX_WIDTH: f32 = 520.0;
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

    let colors = placeholder_button_colors(theme);
    let button = |id: SharedString, label: String, agent: Option<&str>| -> Stateful<Div> {
        let light = MarkLight {
            group: id.clone(),
            color: colors.hovered_text,
        };
        let mark = PaneMark::of(agent, false);
        let mark = lit_pane_mark(mark, BUTTON_TEXT_SIZE, colors.text, Some(light), theme);
        block_button(id, label, Some(mark), colors)
    };
    let shell_button = button("new-shell-tab".into(), t!("menu-new-shell-tab"), None).on_click(
        cx.listener(|area, _, window, cx| {
            area.open_tab(None, cx);
            area.take_keyboard(window, cx);
        }),
    );
    let agent_buttons: Vec<_> =
        agents
            .into_iter()
            .map(|agent| {
                let id = SharedString::from(format!("new-agent-tab-{agent}"));
                button(id, new_agent_tab_label(&agent), Some(&agent)).on_click(cx.listener(
                    move |area, _, window, cx| area.open_agent_tab(None, &agent, window, cx),
                ))
            })
            .collect();

    let buttons = div()
        .mt(px(PLACEHOLDER_FOOTER_GAP))
        .w_full()
        .max_w(px(BUTTONS_MAX_WIDTH))
        .flex()
        .flex_row()
        .flex_wrap()
        .justify_center()
        .gap(px(BUTTON_GAP))
        .child(shell_button)
        .children(agent_buttons);
    let symbol = placeholder_symbol(Icon::Terminal, TERMINAL_ASPECT_RATIO, theme);
    placeholder(symbol, title, caption, theme).child(buttons)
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
