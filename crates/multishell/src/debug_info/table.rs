//! A debug table as drawn, at its full height: in columns, or each row's figures
//! under its name where the panel is too narrow for them.

use gpui::{App, Div, FontWeight, Hsla, Role, SharedString, Stateful, Window, div, prelude::*, px};
use multishell_ui::appearance::{MONOSPACED_FAMILY, code_font};
use multishell_ui::components::disclosure_chevron::disclosure_chevron;
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::screen_reader::{ScreenReaderText, heading_text, read_text};
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{
    COLUMN_CORNER_RADIUS, GLYPH_BUTTON_CORNER_RADIUS, HAIRLINE_THICKNESS, Metrics, text_line_height,
};
use multishell_ui::sized_text::SizedText;
use multishell_ui::text_width::tabular_digits;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::chart::series_color;
use super::table_rows::{
    Cell, ColumnWidth, DebugTable, Disclosure, Heading, OpenableRow, RowLevel, RowName, TableRow,
};
use super::table_sort::{SortColumn, TableSort};

const SIDE_INSET: f32 = 12.0;
const CHEVRON_WIDTH: f32 = 10.0;
const COLUMN_GAP: f32 = 8.0;
/// A nested row's name past its parent's, and again for each level below.
const NESTED_INDENT: f32 = 14.0;
const NESTING_ARROW_GAP: f32 = 4.0;
const TITLE_TOP_PADDING: f32 = 8.0;
const TITLE_BOTTOM_PADDING: f32 = 6.0;
const HEADINGS_BOTTOM_PADDING: f32 = 4.0;
const HEADING_CHEVRON_GAP: f32 = 3.0;
const BLOCK_BOTTOM_PADDING: f32 = 4.0;
const ROW_PADDING: f32 = 5.0;
const CLOSE_ROW_PADDING: f32 = 2.0;
const EMPTY_ROW_PADDING: f32 = 6.0;
const STACKED_LINE_GAP: f32 = 2.0;
const BAND_SQUARE_SIDE: f32 = 7.0;
const BAND_SQUARE_RADIUS: f32 = 2.0;
const BAND_SQUARE_GAP: f32 = 6.0;
const BAR_HEIGHT: f32 = 5.0;
/// So a row holding any memory shows a bar.
const SHORTEST_BAR: f32 = 2.0;

#[derive(Clone, Copy)]
pub(super) struct TableLook {
    pub(super) theme: &'static Theme,
    pub(super) metrics: Metrics,
    /// The block's.
    pub(super) width: f32,
}

impl TableLook {
    fn color(self, key: InterfaceColorKey) -> Hsla {
        self.theme.interface_color(key, InterfaceSection::DebugInfo)
    }

    /// `None` for what takes a share of the rest, or its own words'.
    fn width_of(self, width: ColumnWidth) -> Option<f32> {
        match width {
            ColumnWidth::Fills | ColumnWidth::Fits => None,
            ColumnWidth::Count => Some(count_column_width(self.metrics)),
            ColumnWidth::Duration => Some(duration_column_width(self.metrics)),
            ColumnWidth::Memory => Some(memory_column_width(self.metrics)),
            ColumnWidth::MemoryBar => Some(memory_bar_column_width(self.metrics)),
        }
    }

    fn shows_columns(self, columns_width_in_ems: f32) -> bool {
        self.width >= columns_width_in_ems * self.metrics.body_size()
    }
}

/// `on_sort` is told the order a heading asks for, `on_toggle` the row opened or
/// shut.
pub(super) fn table_block<C: SortColumn + 'static>(
    table: DebugTable<C>,
    look: TableLook,
    on_sort: impl Fn(TableSort<C>, &mut Window, &mut App) + Clone + 'static,
    on_toggle: impl Fn(OpenableRow, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    let shows_columns = look.shows_columns(table.columns_width_in_ems);
    let is_empty = table.rows.is_empty();
    let headings = (shows_columns && !is_empty).then(|| {
        headings(
            table.id,
            table.headings,
            table.sort,
            table.has_chevrons,
            look,
            on_sort,
        )
    });
    let empty = table.empty_text.filter(|_| is_empty).map(|text| {
        ruled(look)
            .px(px(SIDE_INSET))
            .py(px(EMPTY_ROW_PADDING))
            .sized_text(look.metrics.secondary())
            .text_color(look.color(InterfaceColorKey::TextTertiary))
            .child(read_text("empty", text))
    });
    let rows = table.rows.into_iter().enumerate().map(|(index, row)| {
        drawn_row(
            index,
            row,
            shows_columns,
            table.has_chevrons,
            look,
            on_toggle.clone(),
        )
    });
    div()
        .id(table.id)
        .debug_selector(move || table.id.to_owned())
        .flex_none()
        .flex()
        .flex_col()
        .pb(px(BLOCK_BOTTOM_PADDING))
        .rounded(px(COLUMN_CORNER_RADIUS))
        .bg(look.color(InterfaceColorKey::BlockBackground))
        .child(title(table.title, table.caption, look))
        .children(headings)
        .children(empty)
        .children(rows)
}

fn title(title: String, caption: String, look: TableLook) -> Div {
    // A caption that wraps has its last line's baseline here, so equal lines from
    // the top keep the title beside its first.
    div()
        .flex()
        .flex_row()
        .items_start()
        .line_height(px(text_line_height(look.metrics.secondary())))
        .gap(px(COLUMN_GAP))
        .px(px(SIDE_INSET))
        .pt(px(TITLE_TOP_PADDING))
        .pb(px(TITLE_BOTTOM_PADDING))
        .child(
            heading_text("title", title)
                .flex_none()
                .text_size(px(look.metrics.secondary()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(look.color(InterfaceColorKey::Text)),
        )
        .child(
            read_text("caption", caption)
                .min_w_0()
                .text_size(px(look.metrics.caption()))
                .text_color(look.color(InterfaceColorKey::TextTertiary)),
        )
}

fn headings<C: SortColumn + 'static>(
    id: &'static str,
    headings: Vec<Heading<C>>,
    sort: TableSort<C>,
    has_chevrons: bool,
    look: TableLook,
    on_sort: impl Fn(TableSort<C>, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let heading_line_height = text_line_height(look.metrics.caption());
    let cells = headings.into_iter().enumerate().map(|(index, heading)| {
        let (column, title, width) = match heading {
            Heading::Blank(width) => return column_box(width, look),
            Heading::Title {
                column,
                title,
                width,
            } => (column, title, width),
        };
        let chevron = (sort.column == column).then(|| {
            let icon = if sort.is_ascending {
                Icon::ChevronUp
            } else {
                Icon::ChevronDown
            };
            glyph(
                icon,
                InterfaceColorKey::TextSecondary,
                heading_line_height,
                look,
            )
        });
        let color = look.color(match chevron {
            Some(_) => InterfaceColorKey::TextSecondary,
            None => InterfaceColorKey::TextTertiary,
        });
        let selector = format!("{id} {title}");
        let is_figure = width != ColumnWidth::Fills;
        let on_sort = on_sort.clone();
        let button = div()
            .id((id, index))
            .debug_selector(move || selector)
            .role(Role::Button)
            .aria_label(sort.spoken_heading(&title, column))
            .min_w_0()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(HEADING_CHEVRON_GAP))
            .text_color(color)
            .when(is_figure, |button| button.text_right())
            .child(div().min_w_0().child(title))
            .children(chevron)
            .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
            .on_click(move |_, window, cx| on_sort(sort.selecting(column), window, cx));
        column_box(width, look)
            .flex()
            .flex_row()
            .when(is_figure, |cell| cell.justify_end())
            .child(button)
    });
    div()
        .flex()
        .flex_row()
        .items_end()
        .gap(px(COLUMN_GAP))
        .px(px(SIDE_INSET))
        .pb(px(HEADINGS_BOTTOM_PADDING))
        .text_size(px(look.metrics.caption()))
        .line_height(px(heading_line_height))
        .when(has_chevrons, |row| row.child(chevron_slot()))
        .children(cells)
}

/// Centred on the first line of the text beside it.
fn glyph(icon: Icon, color: InterfaceColorKey, line_height: f32, look: TableLook) -> Div {
    div()
        .flex_none()
        .h(px(line_height))
        .flex()
        .items_center()
        .child(
            gpui::svg()
                .flex_none()
                .path(icon.path())
                .size(px(table_glyph_side(look.metrics)))
                .text_color(look.color(color)),
        )
}

fn chevron_slot() -> Div {
    div().flex_none().w(px(CHEVRON_WIDTH))
}

fn column_box(width: ColumnWidth, look: TableLook) -> Div {
    match look.width_of(width) {
        Some(width) => div().flex_none().w(px(width)),
        None if width == ColumnWidth::Fits => div().flex_none(),
        None => div().flex_1().min_w_0(),
    }
}

/// A row's hairline, over its top edge.
fn ruled(look: TableLook) -> Div {
    div()
        .border_t(px(HAIRLINE_THICKNESS))
        .border_color(look.color(InterfaceColorKey::Border))
}

fn drawn_row(
    index: usize,
    row: TableRow,
    shows_columns: bool,
    has_chevrons: bool,
    look: TableLook,
    on_toggle: impl Fn(OpenableRow, &mut Window, &mut App) + 'static,
) -> gpui::AnyElement {
    let metrics = look.metrics;
    let is_nested = matches!(row.level, RowLevel::Nested | RowLevel::NestedClose);
    let text_size = if is_nested {
        metrics.caption()
    } else {
        metrics.secondary()
    };
    let color = look.color(if is_nested {
        InterfaceColorKey::TextSecondary
    } else {
        InterfaceColorKey::Text
    });
    // One height for every face and size in the row, so they share a line.
    let line_height = text_line_height(text_size);
    let chevron = has_chevrons.then(|| {
        let is_expanded = match row.disclosure {
            Disclosure::NotExpandable => None,
            Disclosure::Collapsed(_) => Some(false),
            Disclosure::Expanded(_) => Some(true),
        };
        chevron_slot()
            .h(px(line_height))
            .flex()
            .items_center()
            .justify_center()
            .children(is_expanded.map(|is_expanded| {
                let color = look.color(InterfaceColorKey::TextTertiary);
                disclosure_chevron(is_expanded, table_glyph_side(metrics), color).flex_none()
            }))
    });
    let name = row_name(row.name, line_height, look).flex_1().min_w_0();
    let line = div().flex().flex_row().items_start().gap(px(COLUMN_GAP));
    let content = if shows_columns {
        line.children(chevron).child(name).children(
            row.cells
                .into_iter()
                .map(|cell| drawn_cell(cell, line_height, look)),
        )
    } else {
        let headline = row
            .headline
            .into_iter()
            .map(|cell| drawn_cell(cell, line_height, look));
        let captions = row.captions.into_iter().map(|caption| {
            div()
                .sized_text(metrics.caption())
                .text_color(look.color(InterfaceColorKey::TextSecondary))
                .child(caption)
        });
        let first_line = div()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(COLUMN_GAP))
            .child(name)
            .children(headline);
        line.children(chevron).child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(STACKED_LINE_GAP))
                .child(first_line)
                .children(captions),
        )
    };
    let (frame, padding) = match row.level {
        RowLevel::NestedClose => (div(), CLOSE_ROW_PADDING),
        _ => (ruled(look), ROW_PADDING),
    };
    let hover_fill = look.color(InterfaceColorKey::Fill);
    let frame = frame
        .px(px(SIDE_INSET))
        .py(px(padding))
        .text_size(px(text_size))
        .line_height(px(line_height))
        .text_color(color)
        .font_features(tabular_digits())
        .when(row.level == RowLevel::Total, |frame| {
            frame.font_weight(FontWeight::SEMIBOLD)
        })
        .hover(move |frame| frame.bg(hover_fill))
        .child(content);
    match row.disclosure {
        Disclosure::NotExpandable => frame
            .id(("row", index))
            .reads_as(row.spoken)
            .into_any_element(),
        Disclosure::Collapsed(key) | Disclosure::Expanded(key) => {
            // By what it is, not its place, as a sample can reorder it mid-click.
            let name = SharedString::from(format!("{key:?}"));
            let selector = name.clone();
            frame
                .id(name)
                .debug_selector(move || selector.to_string())
                .role(Role::Button)
                .aria_label(row.spoken)
                .aria_expanded(matches!(row.disclosure, Disclosure::Expanded(_)))
                .on_click(move |_, window, cx| on_toggle(key, window, cx))
                .into_any_element()
        }
    }
}

fn row_name(name: RowName, line_height: f32, look: TableLook) -> Div {
    let metrics = look.metrics;
    match name {
        RowName::Plain(name) => div().child(name),
        RowName::Command(name) => div()
            .font(code_font())
            .text_size(px(metrics.caption()))
            .child(name),
        RowName::InBand(name, band) => div()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(BAND_SQUARE_GAP))
            .child(
                div().h(px(line_height)).flex().items_center().child(
                    div()
                        .size(px(BAND_SQUARE_SIDE))
                        .rounded(px(BAND_SQUARE_RADIUS))
                        .bg(series_color(band, look.theme)),
                ),
            )
            .child(div().min_w_0().child(name)),
        RowName::Nested {
            name,
            indent_level,
            is_monospaced,
        } => {
            let arrow = (indent_level > 0).then(|| {
                glyph(
                    Icon::TurnDownRight,
                    InterfaceColorKey::TextTertiary,
                    line_height,
                    look,
                )
            });
            div()
                .flex()
                .flex_row()
                .items_start()
                .gap(px(NESTING_ARROW_GAP))
                .pl(px(NESTED_INDENT * (indent_level + 1) as f32))
                .children(arrow)
                .child(
                    div()
                        .min_w_0()
                        .when(is_monospaced, |name| name.font_family(MONOSPACED_FAMILY))
                        .child(name),
                )
        }
    }
}

fn drawn_cell(cell: Cell, line_height: f32, look: TableLook) -> Div {
    match cell {
        Cell::Figure(text, width) => column_box(width, look).text_right().child(text),
        Cell::Words(text) => column_box(ColumnWidth::Fills, look)
            .text_color(look.color(InterfaceColorKey::TextSecondary))
            .child(text),
        Cell::Blank(width) => column_box(width, look),
        Cell::Bar(share) => {
            let full = memory_bar_column_width(look.metrics);
            let bar = (share > 0.0).then(|| {
                div()
                    .h(px(BAR_HEIGHT))
                    .w(px((share as f32 * full).max(SHORTEST_BAR)))
                    .rounded_full()
                    .bg(look.color(InterfaceColorKey::SeriesChildren))
            });
            column_box(ColumnWidth::MemoryBar, look)
                .h(px(line_height))
                .flex()
                .items_center()
                .children(bar)
        }
    }
}

/// A debug table's counts.
fn count_column_width(metrics: Metrics) -> f32 {
    (metrics.body_size() * 5.5).round()
}

fn duration_column_width(metrics: Metrics) -> f32 {
    (metrics.body_size() * 4.8).round()
}

fn memory_column_width(metrics: Metrics) -> f32 {
    (metrics.body_size() * 5.5).round()
}

/// Apart from the Total beside it, so the figure's width never moves a bar.
fn memory_bar_column_width(metrics: Metrics) -> f32 {
    (metrics.body_size() * 3.5).round()
}

/// A debug table's chevrons and nesting arrows: the square that draws one as
/// large as an SF Symbol at 8 pt.
fn table_glyph_side(metrics: Metrics) -> f32 {
    (metrics.small() - 1.0) * 1.2
}

#[cfg(test)]
mod tests {
    use multishell_ui::metrics::DEFAULT_UI_FONT_SIZE;

    use super::*;

    #[test]
    fn a_table_stacks_its_rows_below_the_width_its_columns_need_at_the_font_size() {
        let shows_columns = |width, font_size| {
            TableLook {
                theme: multishell_ui::theme::default_theme(),
                metrics: Metrics::new(font_size),
                width,
            }
            .shows_columns(40.0)
        };
        assert!(shows_columns(520.0, DEFAULT_UI_FONT_SIZE));
        assert!(!shows_columns(519.0, DEFAULT_UI_FONT_SIZE));
        assert!(!shows_columns(520.0, DEFAULT_UI_FONT_SIZE + 1.0));
    }

    #[test]
    fn a_run_commands_flags_are_drawn_with_no_signs_joined() {
        let look = TableLook {
            theme: multishell_ui::theme::default_theme(),
            metrics: Metrics::new(DEFAULT_UI_FONT_SIZE),
            width: 520.0,
        };
        let mut name = row_name(RowName::Command("git log --all".into()), 15.0, look);
        assert_eq!(name.text_style().font_features, Some(code_font().features));
    }
}
