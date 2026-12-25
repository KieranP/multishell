//! A file tab's rows, Unified or Split: the gutter's numbers and change bars, the tints edge to
//! edge, and the text in its colours. See docs/design/files/file-tabs.md.

use std::ops::Range;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Axis, Context, Div, Entity, Font, FontStyle, FontWeight, HighlightStyle, Hsla,
    IntoElement, MouseButton, ScrollEvent, StyledText, Window, canvas, div, prelude::*, px,
    relative, transparent_black, uniform_list,
};
use multishell_core::model::review_comment::DiffSide;
use multishell_daemon::LineKind;
use multishell_highlight::Role;
use multishell_ui::components::screen_reader::{ScreenReaderText, announcement};
use multishell_ui::components::scroll_bar::{ScrollExtent, Scrollable, scroll_bar};
use multishell_ui::components::text_highlight::colored_letters;
use multishell_ui::theme::{FileColorKey, InterfaceColorKey, InterfaceSection, Theme};

use super::diff::diff_rows::{DiffRow, FileRows, RowKind};
use super::diff::find_matches::{FindMatch, matches_in_row};
use super::diff::row_gaps::Slot;
use super::diff::text_selection::{TextPoint, selected_on_row};
use super::drag_selecting::follow_drags;
use super::file_tab::FileTab;
use super::review::{GutterMark, GutterMarkColors, gutter_mark, plus_width};
use crate::spoken::file_line;

/// Natural rows are 15 to 18 pt by script; a fixed one a little taller than
/// the font's own keeps Devanagari's marks inside it.
const LINE_SPACING_FACTOR: f32 = 1.45;
/// Above the first row and below the last.
pub(crate) const VERTICAL_INSET: f32 = 6.0;
const SIGN_WIDTH: f32 = 12.0;
const SIGN_LEADING_INSET: f32 = 2.0;
const BAR_WIDTH: f32 = 3.0;
/// How much shorter a change's bar is than its row, which parts it from the next row's.
const BAR_SHORTFALL: f32 = 2.0;
const GUTTER_TRAILING: f32 = 6.0;
pub(super) const SPLIT_DIVIDER_WIDTH: f32 = 1.0;
const STEPPED_BOX_LINE_WIDTH: f32 = 1.5;
const STEPPED_BOX_CORNER_RADIUS: f32 = 3.0;

pub(crate) fn row_height(font_size: f32) -> f32 {
    (font_size * LINE_SPACING_FACTOR).round()
}

/// The gutter follows the widest number, five digits having collided with
/// the sign at a fixed width. Its first column is review's +.
pub(crate) fn gutter_width(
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

/// A stretch of a row's text with one colour and one tint behind it.
#[derive(Debug, PartialEq)]
pub(crate) struct Piece<F, B> {
    pub(crate) range: Range<usize>,
    pub(crate) fore: Option<F>,
    pub(crate) back: Option<B>,
}

/// A row's text cut into pieces, the tint `over` it (find's matches) hiding
/// the one `under` it (the changed words).
pub(crate) fn layered<F: Copy, B: Copy>(
    fore: &[(Range<usize>, F)],
    under: &[(Range<usize>, B)],
    over: &[(Range<usize>, B)],
) -> Vec<Piece<F, B>> {
    let mut cuts: Vec<usize> = fore
        .iter()
        .map(|(range, _)| range)
        .chain(under.iter().map(|(range, _)| range))
        .chain(over.iter().map(|(range, _)| range))
        .flat_map(|range| [range.start, range.end])
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    cuts.windows(2)
        .filter_map(|pair| {
            let (start, end) = (*pair.first()?, *pair.get(1)?);
            let piece = Piece {
                range: start..end,
                fore: covering(fore, start),
                back: covering(over, start).or_else(|| covering(under, start)),
            };
            (piece.fore.is_some() || piece.back.is_some()).then_some(piece)
        })
        .collect()
}

fn covering<T: Copy>(layer: &[(Range<usize>, T)], offset: usize) -> Option<T> {
    layer
        .iter()
        .find(|(range, _)| range.contains(&offset))
        .map(|(_, value)| *value)
}

/// The theme's colours a row reads, copied once a render.
#[derive(Clone, Copy)]
pub(super) struct RowColors {
    background: Hsla,
    text: Hsla,
    removed_text: Hsla,
    line_number: Hsla,
    added: Hsla,
    removed: Hsla,
    added_tint: Hsla,
    removed_tint: Hsla,
    added_part: Hsla,
    removed_part: Hsla,
    padding_tint: Hsla,
    divider: Hsla,
    find_match: Hsla,
    selection: Hsla,
    stepped_border: Hsla,
    comment_mark: Hsla,
    roles: RoleColors,
}

impl RowColors {
    /// The line numbers' colour, quiet on the background of either theme.
    pub(super) fn scroll_thumb(&self) -> Hsla {
        self.line_number
    }
}

#[derive(Clone, Copy)]
struct RoleColors {
    attribute: Hsla,
    comment: Hsla,
    function: Hsla,
    keyword: Hsla,
    number: Hsla,
    punctuation: Hsla,
    string: Hsla,
    kind: Hsla,
    added: Hsla,
    removed: Hsla,
    changed: Hsla,
}

impl RoleColors {
    fn of(self, role: Role) -> Option<Hsla> {
        Some(match role {
            Role::Attribute => self.attribute,
            Role::Comment => self.comment,
            Role::Function => self.function,
            Role::Keyword => self.keyword,
            Role::Number => self.number,
            Role::Punctuation => self.punctuation,
            Role::String => self.string,
            Role::Type => self.kind,
            Role::Added => self.added,
            Role::Removed => self.removed,
            Role::Changed => self.changed,
            Role::Plain => return None,
        })
    }
}

impl RowColors {
    pub(crate) fn of(theme: &Theme) -> RowColors {
        let color = |key| theme.file_color(key);
        let text = color(FileColorKey::Text);
        RowColors {
            background: color(FileColorKey::Background),
            text,
            removed_text: color(FileColorKey::RemovedText),
            line_number: color(FileColorKey::LineNumber),
            added: color(FileColorKey::Added),
            removed: color(FileColorKey::Removed),
            added_tint: color(FileColorKey::AddedBackground),
            removed_tint: color(FileColorKey::RemovedBackground),
            added_part: color(FileColorKey::AddedWordBackground),
            removed_part: color(FileColorKey::RemovedWordBackground),
            padding_tint: color(FileColorKey::PaddingBackground),
            divider: color(FileColorKey::Divider),
            find_match: color(FileColorKey::FindMatch),
            selection: color(FileColorKey::SelectionBackground),
            // No theme key: every theme's text reads against both tints.
            stepped_border: text.opacity(0.55),
            comment_mark: theme
                .interface_color(InterfaceColorKey::Waiting, InterfaceSection::States),
            roles: RoleColors {
                attribute: color(FileColorKey::Attribute),
                comment: color(FileColorKey::Comment),
                function: color(FileColorKey::Function),
                keyword: color(FileColorKey::Keyword),
                number: color(FileColorKey::Number),
                punctuation: color(FileColorKey::Punctuation),
                string: color(FileColorKey::String),
                kind: color(FileColorKey::Type),
                added: color(FileColorKey::Added),
                removed: color(FileColorKey::Removed),
                changed: theme.interface_color(InterfaceColorKey::Changed, InterfaceSection::Git),
            },
        }
    }

    pub(crate) fn background(&self) -> Hsla {
        self.background
    }

    pub(super) fn role(&self, role: Role) -> Hsla {
        self.roles.of(role).unwrap_or(self.text)
    }

    fn tint(&self, kind: RowKind) -> Option<Hsla> {
        match kind {
            RowKind::Added => Some(self.added_tint),
            RowKind::Removed => Some(self.removed_tint),
            RowKind::Padding => Some(self.padding_tint),
            RowKind::Context => None,
        }
    }
}

/// What every row of one column is drawn with.
#[derive(Clone)]
pub(crate) struct Column {
    pub(crate) rows: Arc<Vec<DiffRow>>,
    /// Whose numbers it shows: a split's left is the committed side's.
    pub(crate) numbering: DiffSide,
    pub(crate) gutter_mark: GutterMark,
    pub(crate) gutter_width: f32,
    pub(crate) marks_staging: bool,
    /// Find's matches by row, `None` for a column find does not search.
    pub(crate) matches: Option<Arc<Vec<FindMatch>>>,
    pub(crate) selected_match: Option<FindMatch>,
    pub(crate) selected: Option<Range<TextPoint>>,
}

/// How one render draws the rows.
#[derive(Clone)]
pub(super) struct RowsLook {
    pub(crate) colors: RowColors,
    pub(crate) font: Font,
    pub(crate) font_size: f32,
    pub(crate) row_height: f32,
    /// How far below the row's middle a line's text sits.
    pub(super) text_drop: f32,
    pub(crate) offset_x: f32,
    pub(crate) stepped: Option<Range<usize>>,
    /// The rows are worded only then, as each is built on every draw.
    pub(crate) is_screen_reader_on: bool,
}

impl RowsLook {
    pub(crate) fn new(theme: &Theme, font: Font, font_size: f32, window: &Window) -> RowsLook {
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

impl FileTab {
    /// One list of rows, each holding a column or two, scrolled sideways
    /// by hand so the gutter stays put.
    pub(super) fn rows_view(
        &self,
        columns: Vec<Column>,
        mut look: RowsLook,
        furthest_offset_x: f32,
        window: &mut Window,
        cx: &mut Context<FileTab>,
    ) -> AnyElement {
        let count = columns
            .iter()
            .map(|column| column.rows.len())
            .max()
            .unwrap_or(0);
        // One line down the whole tab: a see-through one would darken over the rows'.
        let divider = std::mem::replace(&mut look.colors.divider, transparent_black());
        let is_split = columns.len() > 1;
        let gaps = self.cards.gaps.clone();
        let slot_count = count + gaps.slot_count();
        let for_rows = (columns.clone(), look.clone());
        let mut list = uniform_list("file-rows", slot_count, move |range, _, _| {
            let (columns, look) = &for_rows;
            range
                .map(|slot| match gaps.at(slot) {
                    Slot::Row(index) => row(index, columns, look).into_any_element(),
                    Slot::Gap { after_row, .. } => gap(after_row, columns, look).into_any_element(),
                })
                .collect::<Vec<_>>()
        })
        .map(|list| match self.cards_over_rows(cx) {
            Some(cards) => list.with_decoration(cards),
            None => list,
        })
        .track_scroll(&self.list)
        .size_full()
        .py(px(VERTICAL_INSET));
        // A sideways swipe moves the text, not the rows.
        list.style().restrict_scroll_to_axis = Some(true);
        let stepped_line = look
            .stepped
            .as_ref()
            .filter(|_| look.is_screen_reader_on)
            .and_then(|stepped| step_announcement(&columns, stepped.start));
        let view = cx.entity();
        let sideways = SidewaysText {
            view: view.clone(),
            furthest: furthest_offset_x,
        };
        let thumb = look.colors.scroll_thumb();
        let upright_bar = scroll_bar(
            SCROLL_BAR,
            Axis::Vertical,
            self.list.clone(),
            thumb,
            window,
            cx,
        );
        let sideways_bar = scroll_bar(
            SIDEWAYS_SCROLL_BAR,
            Axis::Horizontal,
            sideways,
            thumb,
            window,
            cx,
        );
        div()
            .id("file-rows-area")
            .relative()
            .size_full()
            .bg(look.colors.background)
            .cursor_text()
            .on_mouse_down(MouseButton::Left, cx.listener(FileTab::press_rows))
            .on_mouse_down(MouseButton::Right, cx.listener(FileTab::press_for_menu))
            .on_mouse_move(cx.listener(FileTab::hover_gutter))
            .on_hover(cx.listener(|view, is_hovered: &bool, _, cx| {
                if !is_hovered {
                    view.leave_gutter(cx);
                }
            }))
            .when(is_split, |area| area.child(divider_behind_rows(divider)))
            .child(list)
            .child(
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| follow_drags(&view, window),
                )
                .absolute()
                .size_full(),
            )
            // Over the rows, so it hears a gesture before their list scrolls by it.
            .child(div().absolute().inset_0().on_scroll(cx.listener(
                move |view, event: &ScrollEvent, _, cx| {
                    view.wheel(event, look.row_height, furthest_offset_x, cx);
                },
            )))
            .children(stepped_line)
            .child(upright_bar)
            .child(sideways_bar)
            .into_any_element()
    }

    /// A sideways gesture moves the text and is kept from the rows' list, which
    /// would take its stray vertical movement.
    fn wheel(
        &mut self,
        event: &ScrollEvent,
        row_height: f32,
        furthest_offset_x: f32,
        cx: &mut Context<FileTab>,
    ) {
        let now = cx.background_executor().now();
        let Some(sideways) = self.wheel_axis.sideways_movement(event, row_height, now) else {
            return;
        };
        cx.stop_propagation();
        let offset = (self.offset_x - sideways).clamp(0.0, furthest_offset_x);
        if offset != self.offset_x {
            self.offset_x = offset;
            cx.notify();
        }
    }
}

pub(crate) const SCROLL_BAR: &str = "file-tab-scroll-bar";
const SIDEWAYS_SCROLL_BAR: &str = "file-tab-sideways-scroll-bar";

/// A file tab's text moved sideways, which its list knows nothing of.
#[derive(Clone)]
struct SidewaysText {
    view: Entity<FileTab>,
    furthest: f32,
}

impl Scrollable for SidewaysText {
    fn extent(&self, cx: &App) -> ScrollExtent {
        ScrollExtent {
            offset: self.view.read(cx).offset_x,
            furthest: self.furthest,
        }
    }

    fn scroll_to(&self, offset: f32, cx: &mut App) {
        self.view.update(cx, |view, cx| {
            view.offset_x = offset;
            cx.notify();
        });
    }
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
fn gap(after_row: usize, columns: &[Column], look: &RowsLook) -> impl IntoElement {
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

/// A split's divider from the tab's top to its bottom, however few its rows.
fn divider_behind_rows(color: Hsla) -> Div {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left_0()
        .w(relative(0.5))
        .border_r(px(SPLIT_DIVIDER_WIDTH))
        .border_color(color)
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
    let under: Vec<(Range<usize>, Hsla)> = line
        .changed_parts
        .iter()
        .map(|part| (part.clone(), part_tint))
        .collect();
    let mut over: Vec<(Range<usize>, Hsla)> = column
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
    if let Some(selected) = selected.as_ref().filter(|it| !it.range.is_empty()) {
        // The first tint covering a piece wins, so the selection goes over find's.
        over.insert(0, (selected.range.clone(), colors.selection));
    }
    let runs_past_end = selected.is_some_and(|selected| selected.runs_past_end);
    let highlights: Vec<(Range<usize>, HighlightStyle)> = layered(&line.spans, &under, &over)
        .into_iter()
        .map(|piece| {
            let style = HighlightStyle {
                background_color: piece.back,
                ..piece
                    .fore
                    .and_then(|role| Some(role_style(role, colors.roles.of(role)?)))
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
        .bg(colors.background)
        .children(gutter_mark(
            &column.gutter_mark,
            index,
            look.row_height,
            GutterMarkColors {
                mark: colors.comment_mark,
                plus: colors.background,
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

/// The rows of each column, left to right.
pub(super) fn rows_by_column(rows: &FileRows, shows_split: bool) -> Vec<&Arc<Vec<DiffRow>>> {
    match (&rows.split, shows_split) {
        (Some(split), true) => vec![&split.committed, &split.on_disk],
        _ => vec![&rows.unified],
    }
}

/// The columns a file's rows draw in: one for Unified, two for Split, the last
/// the one find searches.
pub(super) fn columns(
    rows: &FileRows,
    shows_split: bool,
    digit_width: f32,
    row_height: f32,
) -> Vec<Column> {
    let column = |lines: &Arc<Vec<DiffRow>>, numbering| Column {
        gutter_width: gutter_width(lines, numbering, digit_width, row_height),
        rows: lines.clone(),
        numbering,
        gutter_mark: GutterMark::default(),
        marks_staging: rows.marks_staging,
        matches: None,
        selected_match: None,
        selected: None,
    };
    match rows_by_column(rows, shows_split).as_slice() {
        [committed, on_disk] => vec![
            column(committed, DiffSide::Committed),
            column(on_disk, DiffSide::OnDisk),
        ],
        unified => unified
            .iter()
            .map(|lines| column(lines, DiffSide::OnDisk))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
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
    fn a_context_diffs_changed_line_takes_the_git_badges_colour() {
        let theme = multishell_ui::theme::default_theme();

        let badge = theme.interface_color(InterfaceColorKey::Changed, InterfaceSection::Git);

        assert_ne!(badge, theme.file_color(FileColorKey::Keyword));
        assert_eq!(RowColors::of(theme).role(Role::Changed), badge);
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

    fn piece(range: Range<usize>, fore: Option<char>, back: Option<char>) -> Piece<char, char> {
        Piece { range, fore, back }
    }

    #[test]
    fn pieces_carry_each_layer_that_covers_them_the_upper_tint_winning_and_skip_bare_text() {
        let fore = [(0..4, 'k'), (6..8, 's')];
        let under = [(2..7, 'u')];
        let over = [(3..5, 'o')];

        let pieces = layered(&fore, &under, &over);

        assert_eq!(
            pieces,
            [
                piece(0..2, Some('k'), None),
                piece(2..3, Some('k'), Some('u')),
                piece(3..4, Some('k'), Some('o')),
                piece(4..5, None, Some('o')),
                piece(5..6, None, Some('u')),
                piece(6..7, Some('s'), Some('u')),
                piece(7..8, Some('s'), None),
            ]
        );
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
