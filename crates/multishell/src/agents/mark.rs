//! The agent at a pane's prompt, drawn as its own mark where the app has art
//! for it and two letters where it does not; with none, an action's play mark
//! or a shell's terminal glyph.

use gpui::{AnyElement, FontWeight, Hsla, IntoElement, SharedString, div, prelude::*, px, svg};
use multishell_core::shared::agents::{AgentMark, CUSTOM_ID, agent};

use crate::appearance::MONOSPACED_FAMILY;
use crate::icons::{Icon, TERMINAL_ASPECT_RATIO};
use crate::theme::Theme;
use crate::words::t;

/// The letters' size, and their tile's corner and wash, as shares of the mark.
const MONOGRAM_TEXT_SHARE: f32 = 0.55;
const MONOGRAM_CORNER_SHARE: f32 = 0.28;
const MONOGRAM_WASH_OPACITY: f32 = 0.16;

/// The catalogue's mark, else letters from the id, which for a custom command
/// are its name's.
pub(crate) fn mark_of(agent_id: &str) -> AgentMark {
    if let Some(agent) = agent(agent_id) {
        return agent.mark.clone();
    }
    if agent_id == CUSTOM_ID {
        return AgentMark::monogram_of(&t!("option-custom-command"));
    }
    AgentMark::monogram_of(agent_id)
}

#[derive(Debug, PartialEq)]
enum MarkArt<'a> {
    Drawn(Icon),
    Letters(&'a str),
}

fn art(mark: &AgentMark) -> MarkArt<'_> {
    match mark {
        AgentMark::Claude => MarkArt::Drawn(Icon::MarkClaude),
        AgentMark::Codex => MarkArt::Drawn(Icon::MarkCodex),
        AgentMark::Copilot => MarkArt::Drawn(Icon::MarkCopilot),
        AgentMark::Gemini => MarkArt::Drawn(Icon::MarkGemini),
        AgentMark::OpenCode => MarkArt::Drawn(Icon::MarkOpenCode),
        AgentMark::Monogram(letters) => MarkArt::Letters(letters),
    }
}

/// What a pane's mark says it holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PaneMark<'a> {
    /// The agent at its prompt, by catalogue id.
    Agent(&'a str),
    Action,
    Shell,
}

impl<'a> PaneMark<'a> {
    /// An agent started in an action's tab is the agent.
    pub(crate) fn of(agent: Option<&'a str>, is_action: bool) -> PaneMark<'a> {
        match agent {
            Some(agent) => PaneMark::Agent(agent),
            None if is_action => PaneMark::Action,
            None => PaneMark::Shell,
        }
    }

    /// Its width as a share of its height.
    fn aspect_ratio(self) -> f32 {
        match self {
            PaneMark::Agent(_) | PaneMark::Action => 1.0,
            PaneMark::Shell => TERMINAL_ASPECT_RATIO,
        }
    }
}

/// What a mark with no colour of its own turns while the pointer is over the
/// group of this name.
pub(crate) struct MarkLight {
    pub(crate) group: SharedString,
    pub(crate) color: Hsla,
}

/// `size` tall. A mark the theme gives no colour, and the letters and the
/// glyphs, take `plain`.
pub(crate) fn pane_mark(mark: PaneMark<'_>, size: f32, plain: Hsla, theme: &Theme) -> AnyElement {
    lit_pane_mark(mark, size, plain, None, theme)
}

/// `pane_mark`, lit with the control it is drawn in.
pub(crate) fn lit_pane_mark(
    mark: PaneMark<'_>,
    size: f32,
    plain: Hsla,
    light: Option<MarkLight>,
    theme: &Theme,
) -> AnyElement {
    let glyph = |icon: Icon, light: Option<MarkLight>| {
        // The terminal is wider than its square, which names line up after.
        div()
            .flex_none()
            .size(px(size))
            .flex()
            .items_center()
            .justify_center()
            .child(
                svg()
                    .path(icon.path())
                    .flex_none()
                    .w(px(size * mark.aspect_ratio()))
                    .h(px(size))
                    .text_color(plain)
                    .when_some(light, |glyph, light| {
                        glyph.group_hover(light.group, |it| it.text_color(light.color))
                    }),
            )
            .into_any_element()
    };
    let agent_id = match mark {
        PaneMark::Agent(agent_id) => agent_id,
        PaneMark::Action => return glyph(Icon::Play, light),
        PaneMark::Shell => return glyph(Icon::Terminal, light),
    };
    let own_color = theme.agent_mark_rgb(agent_id).map(Hsla::from);
    let ink = own_color.unwrap_or(plain);
    let light = light.filter(|_| own_color.is_none());
    match art(&mark_of(agent_id)) {
        MarkArt::Drawn(icon) => svg()
            .path(icon.path())
            .flex_none()
            .size(px(size))
            .text_color(ink)
            .when_some(light, |mark, light| {
                mark.group_hover(light.group, |it| it.text_color(light.color))
            })
            .into_any_element(),
        MarkArt::Letters(letters) => div()
            .flex_none()
            .size(px(size))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(size * MONOGRAM_CORNER_SHARE))
            .bg(ink.opacity(MONOGRAM_WASH_OPACITY))
            .font_family(MONOSPACED_FAMILY)
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(size * MONOGRAM_TEXT_SHARE))
            .line_height(px(size))
            .text_color(ink)
            .when_some(light, |tile, light| {
                tile.group_hover(light.group, |it| {
                    it.text_color(light.color)
                        .bg(light.color.opacity(MONOGRAM_WASH_OPACITY))
                })
            })
            .child(SharedString::from(letters.to_owned()))
            .into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_catalogue_agent_is_drawn_by_its_own_mark() {
        assert_eq!(mark_of("claude"), AgentMark::Claude);
        assert_eq!(
            art(&mark_of("opencode")),
            MarkArt::Drawn(Icon::MarkOpenCode)
        );
    }

    #[test]
    fn an_agent_with_no_art_is_two_letters_and_a_custom_command_its_names() {
        assert_eq!(
            mark_of("wezterm-agent"),
            AgentMark::Monogram("Wa".to_owned())
        );
        assert_eq!(mark_of(CUSTOM_ID), AgentMark::Monogram("Cc".to_owned()));
        assert_eq!(art(&mark_of("wezterm-agent")), MarkArt::Letters("Wa"));
    }

    #[test]
    fn an_action_pane_has_the_play_mark_until_an_agent_is_at_its_prompt() {
        assert_eq!(PaneMark::of(None, true), PaneMark::Action);
        assert_eq!(PaneMark::of(None, false), PaneMark::Shell);
        assert_eq!(
            PaneMark::of(Some("claude"), true),
            PaneMark::Agent("claude")
        );
    }
}
