//! One row drawn: glyph, a split's pane number, the title with the typed
//! letters bold, where it is, then its state and wait, git counts or keys.

use multishell_ui::components::icon_glyph::icon_glyph;
use std::collections::BTreeSet;
use std::ops::Range;

use gpui::{
    AnyElement, Div, FontWeight, HighlightStyle, Hsla, SharedString, Stateful, StyledText, div,
    prelude::*, px,
};
use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_ui::components::corner_badge::{CornerBadgeLayout, with_corner_badge};
use multishell_ui::components::project_icon::{project_icon, project_icon_opacity};
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{GLYPH_BUTTON_CORNER_RADIUS, Metrics};
use multishell_ui::text_width::{TextFace, TextWidth, truncated_line_floor};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};
use unicode_segmentation::UnicodeSegmentation;

use super::layout::{
    ROW_GAP, ROW_INSET, SHORTEST_SPACER, TRAILING_GAP, fitting_form, glyph_column, switcher_glyph,
};
use super::rows::{SwitcherRow, SwitcherRowKind, SwitcherTitle};
use crate::agents::{
    PaneMark, pane_mark, position_badge, position_badge_width, short_elapsed_since,
};
use crate::git_state::{GitBadge, GitBadgeForm, git_counts, git_counts_width, status_summary};
use crate::session_state_dot::{session_state_dot, state_color, worktree_dot};
use crate::spoken::{self, SpokenSwitcherRow, state_name};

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
        .map(|form| title_width(form, metrics.secondary(), look.width_of))
        .collect();
    let fit = middle_fit(
        room,
        &widths,
        !row.location.is_empty(),
        truncated_line_floor(metrics.caption()),
    );
    let title = forms.get(fit.form).cloned();
    // At its own width, capped: the measured one leaves out pixel rounding,
    // and a box a fraction short ellipsizes the title.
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

fn title_width(title: &SwitcherTitle, size: f32, width_of: TextWidth<'_>) -> f32 {
    let is_matched = |offset: &usize| title.matched_offsets.contains(offset);
    let letters: Vec<(usize, &str)> = title.text.graphemes(true).enumerate().collect();
    letters
        .chunk_by(|(a, _), (b, _)| is_matched(a) == is_matched(b))
        .map(|run| {
            let is_bold = run.first().is_some_and(|(offset, _)| is_matched(offset));
            let weight = match is_bold {
                true => FontWeight::BOLD,
                false => FontWeight::NORMAL,
            };
            let text: String = run.iter().map(|(_, letter)| *letter).collect();
            width_of(&text, TextFace::Interface(weight), size)
        })
        .sum()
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
        switcher_glyph(icon, color(InterfaceColorKey::TextSecondary), metrics).into_any_element()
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
            is_unavailable,
        } => project_icon(
            *glyph,
            project_icon_opacity(*is_unavailable),
            *is_unavailable,
            *tint,
            InterfaceSection::QuickSwitcher,
            theme,
            metrics,
        ),
        SwitcherRowKind::Worktree => {
            worktree_dot(row.state, color(InterfaceColorKey::TextTertiary), theme)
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
    let badge = row
        .state
        .map(|state| session_state_dot(state, layout.diameter, theme));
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
                        .text_color(state_color(state, theme))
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
                icon_glyph(
                    Icon::Checkmark,
                    metrics.small(),
                    color(InterfaceColorKey::TextSecondary),
                )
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
    fn a_title_is_measured_with_its_matched_letters_bold() {
        let title = SwitcherTitle {
            text: "fix/é-crash".to_owned(),
            matched_offsets: BTreeSet::from([0, 4, 5, 10]),
        };
        let width_of = |text: &str, face: TextFace, _: f32| {
            let letter = match face {
                TextFace::Interface(FontWeight::BOLD) => 12.0,
                _ => 10.0,
            };
            text.graphemes(true).count() as f32 * letter
        };

        assert_eq!(
            title_width(&title, 11.0, &width_of),
            7.0 * 10.0 + 4.0 * 12.0
        );
    }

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
