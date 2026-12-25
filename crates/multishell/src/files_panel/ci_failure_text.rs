//! What a failed run's report says of one job, on the terminal's background, to
//! select and copy.

use gpui::{App, Div, InteractiveElement, ParentElement, SharedString, Styled, Window, div, px};
use multishell_services::CiFailureExcerpt;
use multishell_ui::appearance::code_font;
use multishell_ui::components::screen_reader::read_text;
use multishell_ui::components::text_field::{TextFieldColors, kept_selectable_text};
use multishell_ui::metrics::Metrics;
use multishell_ui::sized_text::SizedText;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::service_page::PAGE_SIDE_INSET;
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
        ..TextFieldColors::of(theme, InterfaceSection::FilesPanel)
    };
    let key = SharedString::from(format!("{id} {}", excerpt.text));
    let text = kept_selectable_text(key, &excerpt.text, colors, window, cx);
    let cut_note = (excerpt.cut_lines > 0).then(|| {
        let words = t!("panel-ci-lines-cut", count = excerpt.cut_lines);
        read_text(SharedString::from(format!("{id} cut")), words)
            .pb(px(CUT_NOTE_GAP))
            .sized_text(metrics.badge())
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
                .child(log_lines(metrics).debug_selector(move || id).child(text)),
        )
}

fn log_lines(metrics: Metrics) -> Div {
    div().font(code_font()).sized_text(metrics.badge())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jobs_log_joins_no_signs() {
        let mut lines = log_lines(Metrics::new(13.0));
        assert_eq!(lines.text_style().font_features, Some(code_font().features));
    }
}
