//! A tab's rows, Unified or Split: the gutter's numbers and change bars, the tints edge to
//! edge, and the text in its colours. See docs/design/files/file-tabs.md.

use std::ops::Range;
use std::sync::Arc;

use gpui::{
    AnyElement, Div, Font, FontStyle, FontWeight, HighlightStyle, Hsla, IntoElement, StyledText,
    Window, div, prelude::*, px,
};
use multishell_core::model::review_comment::DiffSide;
use multishell_daemon::LineKind;
use multishell_highlight::Role;
use multishell_ui::components::screen_reader::{ScreenReaderText, announcement};
use multishell_ui::components::text_highlight::colored_letters;
use multishell_ui::theme::Theme;

use super::diff::diff_rows::{DiffRow, FileRows, RowKind};
use super::diff::find_matches::{FindMatch, matches_in_row};
use super::diff::layers::layered;
use super::diff::rows_column::{RowsColumn, column_rows};
use super::diff::text_selection::{TextPoint, selected_on_row};
use super::review::{GutterMark, GutterMarkColors, gutter_mark, plus_width};
use super::row_colors::RowColors;
use crate::spoken::file_line;

/// Natural rows are 15 to 18 pt by script; a fixed one a little taller than
/// the font's own keeps Devanagari's marks inside it.
const LINE_SPACING_FACTOR: f32 = 1.45;
/// Above the first row and below the last.
pub(super) const VERTICAL_INSET: f32 = 6.0;
const SIGN_WIDTH: f32 = 12.0;
const SIGN_LEADING_INSET: f32 = 2.0;
const BAR_WIDTH: f32 = 3.0;
/// How much shorter a change's bar is than its row, which parts it from the next row's.
const BAR_SHORTFALL: f32 = 2.0;
const GUTTER_TRAILING: f32 = 6.0;
pub(super) const SPLIT_DIVIDER_WIDTH: f32 = 1.0;
const STEPPED_BOX_LINE_WIDTH: f32 = 1.5;
const STEPPED_BOX_CORNER_RADIUS: f32 = 3.0;

pub(super) fn row_height(font_size: f32) -> f32 {
    (font_size * LINE_SPACING_FACTOR).round()
}

/// The gutter follows the widest number, five digits having collided with
/// the sign at a fixed width. Its first column is review's +.
pub(super) fn gutter_width(
    rows: &[DiffRow],
    numbering: DiffSide,
    digit_width: f32,
    row_height: f32,
) -> f32 {
    let largest = rows
        .iter()
        .filter_map(|row| row.number_on(numbering))
        .max()
        .unwrap_or(1);
    let digits = largest.to_string().len() as f32;
    plus_width(row_height) + digits * digit_width + SIGN_WIDTH + BAR_WIDTH + GUTTER_TRAILING
}

/// What every row of one column is drawn with.
#[derive(Clone)]
pub(super) struct Column {
    pub(super) rows: Arc<Vec<DiffRow>>,
    /// Whose numbers it shows: a split's left is the committed side's.
    numbering: DiffSide,
    pub(super) gutter_mark: GutterMark,
    pub(super) gutter_width: f32,
    marks_staging: bool,
    /// Find's matches by row, `None` for a column find does not search.
    pub(super) matches: Option<Arc<Vec<FindMatch>>>,
    pub(super) selected_match: Option<FindMatch>,
    pub(super) selected: Option<Range<TextPoint>>,
}

/// How one render draws the rows.
#[derive(Clone)]
pub(super) struct RowsLook {
    pub(super) colors: RowColors,
    pub(super) font: Font,
    pub(super) font_size: f32,
    pub(super) row_height: f32,
    /// How far below the row's middle a line's text sits.
    pub(super) text_drop: f32,
    pub(super) offset_x: f32,
    pub(super) stepped: Option<Range<usize>>,
    /// The rows are worded only then, as each is built on every draw.
    pub(super) is_screen_reader_on: bool,
}

impl RowsLook {
    pub(super) fn new(theme: &Theme, font: Font, font_size: f32, window: &Window) -> RowsLook {
        let row_height = row_height(font_size);
        let text_system = window.text_system();
        let font_id = text_system.resolve_font(&font);
        let ascent = f32::from(text_system.ascent(font_id, px(font_size)));
        let descent = f32::from(text_system.descent(font_id, px(font_size))).abs();
        RowsLook {
            colors: RowColors::of(theme),
            font,
            font_size,
            row_height,
            text_drop: text_drop(row_height, ascent + descent),
            offset_x: 0.0,
            stepped: None,
            is_screen_reader_on: window.is_a11y_active(),
        }
    }
}

/// GPUI centres a line in a tall row; this much lower, it sits at the row's foot.
fn text_drop(row_height: f32, text_height: f32) -> f32 {
    ((row_height - text_height) / 2.0).max(0.0)
}

pub(super) fn row(index: usize, columns: &[Column], look: &RowsLook) -> impl IntoElement {
    let cells = columns.iter().map(|column| {
        let line = column.rows.get(index)?;
        let cell = cell(index, line, column, look).children(stepped_box(index, column, look));
        let spoken = look.is_screen_reader_on.then(|| spoken_line(line, column));
        Some(match spoken.flatten() {
            Some(spoken) => {
                let id = match column.numbering {
                    DiffSide::Committed => "committed-line",
                    DiffSide::OnDisk => "line",
                };
                cell.id((id, index)).reads_as(spoken).into_any_element()
            }
            None => cell.into_any_element(),
        })
    });
    across(cells, look)
}

/// A slot review cards open under `after_row`.
pub(super) fn gap(after_row: usize, columns: &[Column], look: &RowsLook) -> impl IntoElement {
    let is_boxed = look
        .stepped
        .as_ref()
        .is_some_and(|stepped| is_gap_within(stepped, after_row));
    let cells = columns
        .iter()
        .map(|column| is_boxed.then(|| stepped_box_past_cards(column.gutter_width, look.colors)));
    across(cells, look)
}

/// Whether the change goes on past the cards under `after_row`.
pub(super) fn is_gap_within(stepped: &Range<usize>, after_row: usize) -> bool {
    stepped.contains(&after_row) && stepped.contains(&(after_row + 1))
}

/// The row's piece of the box around the change last stepped to.
fn stepped_box(index: usize, column: &Column, look: &RowsLook) -> Option<Div> {
    let stepped = look.stepped.as_ref().filter(|it| it.contains(&index))?;
    let line = px(STEPPED_BOX_LINE_WIDTH);
    let radius = px(STEPPED_BOX_CORNER_RADIUS + STEPPED_BOX_LINE_WIDTH / 2.0);
    Some(
        stepped_box_sides(column.gutter_width, look.colors)
            .debug_selector(move || format!("stepped-box {index}"))
            .when(stepped.start == index, |edge| {
                edge.border_t(line).rounded_t(radius)
            })
            .when(stepped.end == index + 1, |edge| {
                edge.border_b(line).rounded_b(radius)
            }),
    )
}

/// The box where cards part its change's rows.
pub(super) fn stepped_box_past_cards(gutter_width: f32, colors: RowColors) -> AnyElement {
    stepped_box_sides(gutter_width, colors)
        .debug_selector(|| "stepped-box-past-cards".to_owned())
        .into_any_element()
}

/// Over the text alone, clear of the gutter, half a line in from either end.
fn stepped_box_sides(gutter_width: f32, colors: RowColors) -> Div {
    let inset = STEPPED_BOX_LINE_WIDTH / 2.0;
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(gutter_width + inset))
        .right(px(inset))
        .border_l(px(STEPPED_BOX_LINE_WIDTH))
        .border_r(px(STEPPED_BOX_LINE_WIDTH))
        .border_color(colors.stepped_border)
}

/// What a screen reader says of a line; a split's two sides share their
/// unchanged lines, which the right one alone reads.
fn spoken_line(line: &DiffRow, column: &Column) -> Option<String> {
    let (kind, number) = match line.kind {
        RowKind::Added => (LineKind::Added, line.new_number),
        RowKind::Removed => (LineKind::Removed, line.old_number),
        RowKind::Context if column.numbering == DiffSide::OnDisk => {
            (LineKind::Context, line.new_number)
        }
        RowKind::Context | RowKind::Padding => return None,
    };
    let is_staged = column.marks_staging.then_some(line.is_staged);
    Some(file_line(kind, number?, is_staged, &line.text))
}

/// Says the first line of the change at `row`, a step there moving no focus.
pub(super) fn step_announcement(
    columns: &[Column],
    row: usize,
) -> Option<impl IntoElement + use<>> {
    let line = columns
        .iter()
        .rev()
        .find_map(|column| spoken_line(column.rows.get(row)?, column))?;
    Some(announcement("stepped-change", line))
}

/// One slot of the list, each column's cell in it or left blank.
fn across(cells: impl ExactSizeIterator<Item = Option<AnyElement>>, look: &RowsLook) -> Div {
    side_by_side(cells, look).h(px(look.row_height))
}

/// Each column's content, as tall as the tallest, a split's divider between.
pub(super) fn side_by_side<Cell: IntoIterator<Item = AnyElement>>(
    cells: impl ExactSizeIterator<Item = Cell>,
    look: &RowsLook,
) -> Div {
    let count = cells.len();
    let cells = cells.enumerate().map(|(position, cell)| {
        div()
            .debug_selector(|| format!("diff-column {position}"))
            .relative()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .children(cell)
            .when(position + 1 < count, |cell| {
                cell.border_r(px(SPLIT_DIVIDER_WIDTH))
                    .border_color(look.colors.divider)
            })
    });
    div()
        .flex()
        .flex_row()
        .w_full()
        .font(look.font.clone())
        .text_size(px(look.font_size))
        .line_height(px(look.row_height))
        .children(cells)
}

fn role_style(role: Role, color: Hsla) -> HighlightStyle {
    HighlightStyle {
        font_style: (role == Role::Comment).then_some(FontStyle::Italic),
        ..colored_letters(color)
    }
}

fn cell(index: usize, line: &DiffRow, column: &Column, look: &RowsLook) -> Div {
    let colors = look.colors;
    let text_color = match line.kind {
        RowKind::Removed => colors.removed_text,
        _ => colors.text,
    };
    let part_tint = match line.kind {
        RowKind::Removed => colors.removed_part,
        _ => colors.added_part,
    };
    let changed: Vec<(Range<usize>, Hsla)> = line
        .changed_parts
        .iter()
        .map(|part| (part.clone(), part_tint))
        .collect();
    let found: Vec<(Range<usize>, Hsla)> = column
        .matches
        .iter()
        .flat_map(|matches| matches_in_row(matches, index))
        .map(|found| {
            let is_selected = column.selected_match.as_ref() == Some(found);
            let tint = if is_selected {
                colors.selection
            } else {
                colors.find_match
            };
            (found.range.clone(), tint)
        })
        .collect();
    let selected = column
        .selected
        .as_ref()
        .and_then(|selected| selected_on_row(selected, index, line.text.len()));
    let selection: Vec<(Range<usize>, Hsla)> = selected
        .iter()
        .map(|selected| (selected.range.clone(), colors.selection))
        .collect();
    let runs_past_end = selected.is_some_and(|selected| selected.runs_past_end);
    let highlights: Vec<(Range<usize>, HighlightStyle)> =
        layered(&line.spans, [&selection, &found, &changed])
            .into_iter()
            .map(|piece| {
                let style = HighlightStyle {
                    background_color: piece.back,
                    ..piece
                        .fore
                        .and_then(|role| Some(role_style(role, colors.colored_role(role)?)))
                        .unwrap_or_default()
                };
                (piece.range, style)
            })
            .collect();
    let text = StyledText::new(line.text.clone()).with_highlights(highlights);
    div()
        .flex()
        .flex_row()
        .size_full()
        .child(gutter(index, line, column, look))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .when_some(colors.tint(line.kind), |area, tint| area.bg(tint))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(-look.offset_x))
                        .right_0()
                        .flex()
                        .flex_row()
                        .whitespace_nowrap()
                        .text_color(text_color)
                        .child(
                            // Dropped by a taller line, not moved, so its bands still fill the row.
                            div()
                                .flex_none()
                                .line_height(px(look.row_height + 2.0 * look.text_drop))
                                .child(text),
                        )
                        .when(runs_past_end, |line| {
                            line.child(div().flex_1().h_full().bg(colors.selection))
                        }),
                )
                .relative(),
        )
}

/// The number, then the sign and bar of a change: a staged one hollow and
/// an unstaged one filled, as Zed draws them, the sign saying it beside the colour.
fn gutter(index: usize, line: &DiffRow, column: &Column, look: &RowsLook) -> impl IntoElement {
    let colors = look.colors;
    let mark = match line.kind {
        RowKind::Added => Some((colors.added, "+")),
        RowKind::Removed => Some((colors.removed, "−")),
        RowKind::Context | RowKind::Padding => None,
    };
    let is_hollow = column.marks_staging && line.is_staged;
    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .w(px(column.gutter_width))
        .h_full()
        .relative()
        .bg(colors.background())
        .children(gutter_mark(
            &column.gutter_mark,
            index,
            look.row_height,
            GutterMarkColors {
                mark: colors.comment_mark,
                plus: colors.background(),
                dragged: colors.selection,
            },
        ))
        .child(
            div()
                .relative()
                .top(px(look.text_drop))
                .flex_1()
                .text_right()
                .text_color(colors.line_number)
                .children(
                    line.number_on(column.numbering)
                        .map(|number| number.to_string()),
                ),
        )
        .child(div().flex_none().w(px(GUTTER_TRAILING / 2.0)))
        .child(
            div()
                .relative()
                .top(px(look.text_drop))
                .flex_none()
                .w(px(SIGN_WIDTH))
                .pl(px(SIGN_LEADING_INSET))
                .font_weight(FontWeight::NORMAL)
                .children(mark.map(|(color, sign)| div().text_color(color).child(sign))),
        )
        .child(
            div()
                .flex_none()
                .w(px(BAR_WIDTH))
                .h(px(look.row_height - BAR_SHORTFALL))
                .when_some(mark, |bar, (color, _)| {
                    if is_hollow {
                        bar.border_1().border_color(color)
                    } else {
                        bar.bg(color)
                    }
                }),
        )
        .child(div().flex_none().w(px(GUTTER_TRAILING / 2.0)))
}

/// The columns a file's rows draw in: one for Unified, two for Split, the last
/// the one find searches.
pub(super) fn columns(
    rows: &FileRows,
    shows_split: bool,
    digit_width: f32,
    row_height: f32,
) -> Vec<Column> {
    let shown = RowsColumn::drawn(rows, shows_split).iter();
    shown
        .filter_map(|column| {
            let lines = column_rows(rows, *column)?;
            let numbering = column.numbering();
            Some(Column {
                gutter_width: gutter_width(lines, numbering, digit_width, row_height),
                rows: lines.clone(),
                numbering,
                gutter_mark: GutterMark::default(),
                marks_staging: rows.marks_staging,
                matches: None,
                selected_match: None,
                selected: None,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use gpui::{Context, canvas};

    use super::*;

    #[test]
    fn a_rows_spare_height_goes_above_its_text_and_a_tight_row_moves_none() {
        assert_eq!(text_drop(17.0, 14.0), 1.5);
        assert_eq!(text_drop(17.0, 18.0), 0.0);
    }

    #[test]
    fn a_translucent_role_colour_keeps_its_alpha_over_opaque_text() {
        let comment = gpui::hsla(0.6, 0.1, 0.15, 0.38);
        let text = gpui::TextStyle {
            color: gpui::hsla(0.6, 0.1, 0.15, 0.92),
            ..gpui::TextStyle::default()
        };

        let drawn = text.highlight(role_style(Role::String, comment)).color;

        assert!((drawn.a - 0.38).abs() < 0.001, "{drawn:?}");
        assert!((drawn.l - 0.15).abs() < 0.001, "{drawn:?}");
    }

    #[test]
    fn a_comment_is_italic_and_other_roles_upright() {
        let color = gpui::hsla(0.0, 0.0, 0.0, 1.0);

        assert_eq!(
            role_style(Role::Comment, color).font_style,
            Some(FontStyle::Italic)
        );
        assert_eq!(role_style(Role::Keyword, color).font_style, None);
    }

    struct RowOfCode {
        font: Font,
        drawn_in: Option<Font>,
    }

    impl Render for RowOfCode {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = multishell_ui::theme::default_theme();
            let look = RowsLook::new(theme, self.font.clone(), 12.0, window);
            let view = cx.entity();
            let code = canvas(
                move |_, window, cx| {
                    let font = window.text_style().font();
                    view.update(cx, |view, _| view.drawn_in = Some(font));
                },
                |_, (), _, _| {},
            );
            side_by_side([[code.into_any_element()]].into_iter(), &look)
        }
    }

    #[gpui::test]
    fn code_is_drawn_in_its_font_with_its_signs_joined_or_not(cx: &mut gpui::TestAppContext) {
        for features in [
            gpui::FontFeatures::default(),
            gpui::FontFeatures::disable_ligatures(),
        ] {
            let font = Font {
                features,
                ..gpui::font("Fira Code")
            };
            let (view, cx) = cx.add_window_view(|_, _| RowOfCode {
                font: font.clone(),
                drawn_in: None,
            });

            assert_eq!(
                view.read_with(cx, |view, _| view.drawn_in.clone()),
                Some(font)
            );
        }
    }

    #[test]
    fn the_gutter_grows_with_the_widest_number_on_its_side() {
        let row = |old, new| DiffRow {
            kind: RowKind::Context,
            old_number: old,
            new_number: new,
            text: gpui::SharedString::default(),
            is_staged: false,
            changed_parts: Vec::new(),
            spans: Vec::new(),
            source: None,
        };
        let rows = [row(Some(9), Some(12_345))];

        let committed = gutter_width(&rows, DiffSide::Committed, 7.0, 17.0);
        let on_disk = gutter_width(&rows, DiffSide::OnDisk, 7.0, 17.0);

        assert_eq!(on_disk - committed, 4.0 * 7.0);
    }
}
