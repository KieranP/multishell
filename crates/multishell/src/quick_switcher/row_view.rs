//! One row drawn: glyph, a split's pane number, the title with the typed
//! letters bold, where it is, then its state and wait, git counts or keys.

use std::collections::BTreeSet;
use std::ops::Range;

use gpui::{
    AnyElement, Div, FontWeight, HighlightStyle, Hsla, SharedString, Stateful, StyledText, div,
    prelude::*, px, svg,
};
use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_ui::components::corner_badge::{CornerBadgeLayout, with_corner_badge};
use multishell_ui::components::project_icon::project_icon;
use multishell_ui::components::state_dot::{StateDotKind, state_dot};
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{GLYPH_BUTTON_CORNER_RADIUS, Metrics, STATE_DOT_DIAMETER};
use multishell_ui::text_width::{TextFace, TextWidth, truncated_line_floor};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};
use unicode_segmentation::UnicodeSegmentation;

use super::layout::{
    GLYPH_OVERHANG, ROW_GAP, ROW_INSET, SHORTEST_SPACER, TRAILING_GAP, fitting_form, glyph_column,
};
use super::rows::{SwitcherRow, SwitcherRowKind};
use crate::agents::{
    PaneMark, pane_mark, position_badge, position_badge_width, short_elapsed_since,
};
use crate::git_state::{GitBadge, GitBadgeForm, status_summary};
use crate::sidebar::{git_counts, git_counts_width};
use crate::spoken::{self, SpokenSwitcherRow, state_name};
use crate::tabs::{dot_color_key, dot_kind};

/// What a row is drawn with besides itself.
pub(super) struct RowLook<'a> {
    pub(super) is_selected: bool,
    /// The list's width inside its padding.
    pub(super) width: f32,
    pub(super) now: ContinuousInstant,
    pub(super) theme: &'a Theme,
    pub(super) metrics: Metrics,
    pub(super) width_of: TextWidth<'a>,
}

/// What a row's middle has room for once its glyph, badge and trailing part are drawn: the title's
/// form and width, and the location's width, `None` where it is too narrow to say anything.
#[derive(Debug, PartialEq)]
struct MiddleFit {
    form: usize,
    title_width: f32,
    location_width: Option<f32>,
}

/// The title takes its room first.
fn middle_fit(
    room: f32,
    title_widths: &[f32],
    has_location: bool,
    location_floor: f32,
) -> MiddleFit {
    let form = fitting_form(title_widths, room);
    let title_width = title_widths
        .get(form)
        .copied()
        .unwrap_or_default()
        .min(room);
    let left = room - title_width - ROW_GAP;
    MiddleFit {
        form,
        title_width,
        location_width: (has_location && left >= location_floor).then_some(left),
    }
}

pub(super) fn switcher_row(id: usize, row: &SwitcherRow, look: &RowLook<'_>) -> Stateful<Div> {
    let theme = look.theme;
    let metrics = look.metrics;
    let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
    let wash = look
        .is_selected
        .then(|| color(InterfaceColorKey::SelectionBackground));
    let (trailing, trailing_width) = trailing(row, look);
    let badge = row.position.map(|(number, _)| {
        (
            position_badge(number, color(InterfaceColorKey::TextTertiary), metrics),
            position_badge_width(number, metrics, look.width_of) + ROW_GAP,
        )
    });
    let end = match trailing {
        Some(_) => ROW_GAP + trailing_width,
        None => 0.0,
    };
    let room = look.width
        - 2.0 * ROW_INSET
        - glyph_column(metrics)
        - ROW_GAP
        - badge.as_ref().map_or(0.0, |(_, width)| *width)
        - ROW_GAP
        - SHORTEST_SPACER
        - end;
    let forms = row.title_forms();
    let widths: Vec<f32> = forms
        .iter()
        .map(|form| {
            (look.width_of)(
                &form.text,
                TextFace::Interface(FontWeight::NORMAL),
                metrics.secondary(),
            )
        })
        .collect();
    let fit = middle_fit(
        room,
        &widths,
        !row.location.is_empty(),
        truncated_line_floor(metrics.caption()),
    );
    let title = forms.get(fit.form).cloned();
    // At its own width, capped: the measured one leaves out bold letters and
    // pixel rounding, and a box a fraction short ellipsizes the title.
    let title = title.map(|form| {
        div()
            .flex_none()
            .max_w(px(room.max(0.0)))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis_middle()
            .text_size(px(metrics.secondary()))
            .text_color(color(InterfaceColorKey::Text))
            .child(bolded(&form.text, &form.matched_offsets))
    });
    let location = fit.location_width.map(|width| {
        div()
            .min_w_0()
            .max_w(px(width))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis_start()
            .text_size(px(metrics.caption()))
            .text_color(color(InterfaceColorKey::TextTertiary))
            .child(SharedString::from(row.location.clone()))
    });
    div()
        .id(("switcher-row", id))
        .debug_selector(move || format!("switcher-row {id}"))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ROW_GAP))
        .h(px(metrics.row_height()))
        .px(px(ROW_INSET))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .when_some(wash, |row, wash| row.bg(wash))
        .child(
            div()
                .flex_none()
                .flex()
                .justify_center()
                .w(px(glyph_column(metrics)))
                .child(glyph(row, wash, theme, metrics)),
        )
        .children(badge.map(|(badge, _)| badge))
        .children(title)
        .children(location)
        .child(
            div()
                .debug_selector(move || format!("switcher-row-spacer {id}"))
                .flex_1()
                .min_w(px(SHORTEST_SPACER)),
        )
        .children(trailing.map(|trailing| {
            div()
                .debug_selector(move || format!("switcher-row-end {id}"))
                .flex_none()
                .child(trailing)
        }))
}

/// What a screen reader says for `row`, as of `now`.
pub(super) fn spoken_row(row: &SwitcherRow, now: ContinuousInstant) -> String {
    let since = row.since.filter(|_| row.state.is_some());
    spoken::switcher_row(SpokenSwitcherRow {
        title: &row.title,
        location: &row.location,
        position: row.position,
        state: row.state,
        elapsed: short_elapsed_since(since, now),
        is_checked: row.is_checked,
        shortcut: row.shortcut.as_deref(),
    })
}

/// The typed letters bold, as runs of matched and unmatched characters.
fn bolded(text: &str, matched: &BTreeSet<usize>) -> StyledText {
    let bold = HighlightStyle {
        font_weight: Some(FontWeight::BOLD),
        ..HighlightStyle::default()
    };
    let runs: Vec<(Range<usize>, HighlightStyle)> = text
        .grapheme_indices(true)
        .enumerate()
        .filter(|(offset, _)| matched.contains(offset))
        .map(|(_, (start, letter))| (start..start + letter.len(), bold))
        .collect();
    StyledText::new(text.to_owned()).with_highlights(runs)
}

/// What the row is, drawn as the sidebar and the tab strip draw the same thing.
fn glyph(row: &SwitcherRow, wash: Option<Hsla>, theme: &Theme, metrics: Metrics) -> AnyElement {
    let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
    let symbol = |icon: Icon| {
        svg()
            .path(icon.path())
            .size(px(metrics.glyph() + 2.0 * GLYPH_OVERHANG))
            .m(px(-GLYPH_OVERHANG))
            .text_color(color(InterfaceColorKey::TextSecondary))
            .into_any_element()
    };
    match &row.kind {
        SwitcherRowKind::Agent(agent) => {
            pane_glyph(PaneMark::Agent(agent), row, wash, theme, metrics)
        }
        SwitcherRowKind::Shell { is_action } => {
            pane_glyph(PaneMark::of(None, *is_action), row, wash, theme, metrics)
        }
        SwitcherRowKind::Command => symbol(Icon::Command),
        SwitcherRowKind::File | SwitcherRowKind::FileTab => symbol(Icon::DocumentText),
        SwitcherRowKind::AllChangesTab => symbol(Icon::PlusMinus),
        SwitcherRowKind::Project {
            glyph,
            tint,
            is_missing,
        } => project_icon(
            *glyph,
            1.0,
            *is_missing,
            *tint,
            InterfaceSection::QuickSwitcher,
            theme,
            metrics,
        ),
        SwitcherRowKind::Worktree => {
            let diameter = STATE_DOT_DIAMETER * theme.state_dot_scale();
            match row.state {
                None => state_dot(
                    StateDotKind::Ring,
                    color(InterfaceColorKey::TextTertiary),
                    diameter,
                ),
                Some(state) => state_dot(
                    dot_kind(state),
                    theme.interface_color(dot_color_key(state), InterfaceSection::States),
                    diameter,
                ),
            }
        }
    }
}

/// The pane's mark with its state on the corner, ringed in the panel's
/// colour under the row's wash.
fn pane_glyph(
    mark: PaneMark<'_>,
    row: &SwitcherRow,
    wash: Option<Hsla>,
    theme: &Theme,
    metrics: Metrics,
) -> AnyElement {
    let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
    let size = metrics.pane_glyph_size();
    let layout = CornerBadgeLayout::on_glyph(size, theme.state_dot_scale());
    let badge = row.state.map(|state| {
        let dot = theme.interface_color(dot_color_key(state), InterfaceSection::States);
        state_dot(dot_kind(state), dot, layout.diameter)
    });
    with_corner_badge(
        pane_mark(mark, size, color(InterfaceColorKey::TextSecondary), theme),
        badge,
        layout,
        color(InterfaceColorKey::Background),
        wash,
    )
    .into_any_element()
}

/// The row's end and its width: a pane's state and wait, a worktree's git
/// counts, or a command's tick and keys.
fn trailing(row: &SwitcherRow, look: &RowLook<'_>) -> (Option<AnyElement>, f32) {
    let theme = look.theme;
    let metrics = look.metrics;
    let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
    let width_of = look.width_of;
    match &row.kind {
        SwitcherRowKind::Agent(_) | SwitcherRowKind::Shell { .. } => {
            let Some(state) = row.state else {
                return (None, 0.0);
            };
            let name = state_name(Some(state));
            let elapsed = short_elapsed_since(row.since, look.now);
            let mut width = width_of(
                &name,
                TextFace::Interface(FontWeight::SEMIBOLD),
                metrics.caption(),
            );
            if let Some(elapsed) = &elapsed {
                width += TRAILING_GAP
                    + width_of(
                        elapsed,
                        TextFace::Interface(FontWeight::NORMAL),
                        metrics.caption(),
                    );
            }
            let element = div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(TRAILING_GAP))
                .whitespace_nowrap()
                .text_size(px(metrics.caption()))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(
                            theme.interface_color(dot_color_key(state), InterfaceSection::States),
                        )
                        .child(SharedString::from(name)),
                )
                .children(elapsed.map(|elapsed| {
                    div()
                        .text_color(color(InterfaceColorKey::TextTertiary))
                        .child(SharedString::from(elapsed))
                }));
            (Some(element.into_any_element()), width)
        }
        SwitcherRowKind::Worktree => {
            let badged = row
                .status
                .as_ref()
                .and_then(|status| Some((GitBadge::of(status, GitBadgeForm::Full)?, status)));
            let Some((badge, status)) = badged else {
                return (None, 0.0);
            };
            let width = git_counts_width(&badge, metrics, width_of);
            let counts = git_counts(
                badge,
                color(InterfaceColorKey::TextTertiary),
                theme,
                metrics,
            );
            let counts = div()
                .id("git-counts")
                .child(counts)
                .with_tooltip(status_summary(status));
            (Some(counts.into_any_element()), width)
        }
        SwitcherRowKind::Command => {
            let tick = row.is_checked.then(|| {
                svg()
                    .path(Icon::Checkmark.path())
                    .size(px(metrics.small()))
                    .text_color(color(InterfaceColorKey::TextSecondary))
            });
            let mut width = if row.is_checked { metrics.small() } else { 0.0 };
            if let Some(shortcut) = &row.shortcut {
                let gap = if row.is_checked { TRAILING_GAP } else { 0.0 };
                width += gap
                    + width_of(
                        shortcut,
                        TextFace::Interface(FontWeight::NORMAL),
                        metrics.caption(),
                    );
            }
            if width == 0.0 {
                return (None, 0.0);
            }
            let element = div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(TRAILING_GAP))
                .whitespace_nowrap()
                .text_size(px(metrics.caption()))
                .text_color(color(InterfaceColorKey::TextSecondary))
                .children(tick)
                .children(row.shortcut.clone().map(SharedString::from));
            (Some(element.into_any_element()), width)
        }
        SwitcherRowKind::Project { .. }
        | SwitcherRowKind::File
        | SwitcherRowKind::FileTab
        | SwitcherRowKind::AllChangesTab => (None, 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_location_too_narrow_to_say_anything_is_not_drawn() {
        let fit = middle_fit(300.0, &[200.0], true, 39.0);
        assert_eq!(fit.location_width, Some(92.0));
        let fit = middle_fit(230.0, &[200.0], true, 39.0);
        assert_eq!(fit.location_width, None);
    }

    #[test]
    fn a_title_wider_than_its_room_takes_its_last_form_cut_to_the_room() {
        let fit = middle_fit(100.0, &[300.0, 200.0, 150.0], true, 39.0);
        assert_eq!(fit.form, 2);
        assert_eq!(fit.title_width, 100.0);
        assert_eq!(fit.location_width, None);
    }
}
