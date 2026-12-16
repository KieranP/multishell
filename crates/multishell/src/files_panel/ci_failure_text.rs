//! What a failed run's report says of one job, on the terminal's background, to
//! select and copy.

use gpui::{
    App, Div, ElementId, InteractiveElement, ParentElement, SharedString, Styled, Window, div, px,
};
use multishell_daemon::CiFailureExcerpt;

use super::service_page::PAGE_SIDE_INSET;
use crate::appearance::MONOSPACED_FAMILY;
use crate::components::screen_reader::read_text;
use crate::components::text_field::{TextField, TextFieldColors};
use crate::metrics::{Metrics, text_line_height};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;

const PADDING: f32 = 8.0;
const CORNER_RADIUS: f32 = 6.0;
const OUTER_GAP: f32 = 6.0;
const CUT_NOTE_GAP: f32 = 4.0;

/// In from the page's side by `indent`, under what it tells of. Other text in
/// its place starts unselected.
pub(super) fn failure_text(
    id: String,
    excerpt: &CiFailureExcerpt,
    indent: f32,
    theme: &Theme,
    metrics: Metrics,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
    let colors = TextFieldColors {
        text: color(InterfaceColorKey::TextSecondary),
        placeholder: color(InterfaceColorKey::TextTertiary),
        selection: color(InterfaceColorKey::SelectionBackground),
    };
    let key = SharedString::from(format!("{id} {}", excerpt.text));
    let text = window.use_keyed_state(ElementId::Name(key), cx, |window, cx| {
        TextField::selectable_text(&excerpt.text, colors, window, cx)
    });
    text.update(cx, |text, cx| text.set_colors(colors, cx));
    let cut_note = (excerpt.cut_lines > 0).then(|| {
        let words = t!("panel-ci-lines-cut", count = excerpt.cut_lines);
        read_text(SharedString::from(format!("{id} cut")), words)
            .pb(px(CUT_NOTE_GAP))
            .text_size(px(metrics.badge()))
            .text_color(color(InterfaceColorKey::TextTertiary))
    });
    div()
        .flex_none()
        .pl(px(PAGE_SIDE_INSET + indent))
        .pr(px(PAGE_SIDE_INSET))
        .py(px(OUTER_GAP))
        .child(
            div()
                .p(px(PADDING))
                .rounded(px(CORNER_RADIUS))
                .bg(theme.terminal_background())
                .children(cut_note)
                .child(
                    div()
                        .debug_selector(move || id)
                        .font_family(MONOSPACED_FAMILY)
                        .text_size(px(metrics.badge()))
                        .line_height(px(text_line_height(metrics.badge())))
                        .child(text),
                ),
        )
}
