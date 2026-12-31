//! Where the icon picker's headers and cells lie in its scrolled content, and
//! where an arrow leads. A cell is named by its place in the picker's order.

use std::ops::Range;

const COLUMNS: usize = 10;
pub(super) const CELL_SIDE: f32 = 26.0;
const CELL_GAP: f32 = 2.0;
pub(super) const CONTENT_WIDTH: f32 = COLUMNS as f32 * CELL_SIDE + (COLUMNS - 1) as f32 * CELL_GAP;
pub(super) const HEADER_HEIGHT: f32 = 18.0;
const VERTICAL_INSET: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Left,
    Right,
    Up,
    Down,
}

struct CellRow {
    cells: Range<usize>,
    top: f32,
}

struct GroupSpan {
    top: f32,
    bottom: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PlacedCell {
    pub(super) index: usize,
    pub(super) left: f32,
    pub(super) top: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PlacedHeader {
    pub(super) group: usize,
    pub(super) top: f32,
}

pub(super) struct PickerLayout {
    groups: Vec<GroupSpan>,
    rows: Vec<CellRow>,
    height: f32,
    viewport_height: f32,
}

impl PickerLayout {
    /// Each group starts a row, so a short last row moves no column below it.
    pub(super) fn new(
        group_sizes: impl IntoIterator<Item = usize>,
        viewport_height: f32,
    ) -> PickerLayout {
        let (mut groups, mut rows) = (Vec::new(), Vec::new());
        let (mut first, mut y) = (0, VERTICAL_INSET);
        for size in group_sizes {
            let (top, end) = (y, first + size);
            y += HEADER_HEIGHT + CELL_GAP;
            while first < end {
                let next = (first + COLUMNS).min(end);
                rows.push(CellRow {
                    cells: first..next,
                    top: y,
                });
                y += CELL_SIDE + CELL_GAP;
                first = next;
            }
            groups.push(GroupSpan {
                top,
                bottom: y - CELL_GAP,
            });
        }
        PickerLayout {
            groups,
            rows,
            height: y - CELL_GAP + VERTICAL_INSET,
            viewport_height,
        }
    }

    pub(super) fn height(&self) -> f32 {
        self.height
    }

    pub(super) fn furthest_scroll(&self) -> f32 {
        (self.height - self.viewport_height).max(0.0)
    }

    /// Left and Right run on through the rows. Up and Down hold the column, or
    /// take a shorter row's last cell. An arrow with nowhere to go stays.
    pub(super) fn destination(&self, from: usize, step: Step) -> usize {
        let last = self.rows.last().map_or(0, |row| row.cells.end - 1);
        let mut rows = self.rows.iter().enumerate();
        let Some((index, row)) = rows.find(|(_, row)| row.cells.contains(&from)) else {
            return from;
        };
        let beside = match step {
            Step::Left => return from.saturating_sub(1),
            Step::Right => return (from + 1).min(last),
            Step::Up => index.checked_sub(1),
            Step::Down => Some(index + 1),
        };
        let column = from - row.cells.start;
        beside
            .and_then(|beside| self.rows.get(beside))
            .map_or(from, |row| {
                (row.cells.start + column).min(row.cells.end - 1)
            })
    }

    pub(super) fn scroll_centring(&self, cell: usize) -> f32 {
        let row = self.rows.iter().find(|row| row.cells.contains(&cell));
        let middle = row.map_or(0.0, |row| row.top + CELL_SIDE / 2.0);
        (middle - self.viewport_height / 2.0).clamp(0.0, self.furthest_scroll())
    }

    pub(super) fn scroll_to_group(&self, group: usize) -> f32 {
        let top = self.groups.get(group).map_or(0.0, |group| group.top);
        top.min(self.furthest_scroll())
    }

    pub(super) fn cells_in_view(&self, scrolled: f32) -> impl Iterator<Item = PlacedCell> {
        self.rows
            .iter()
            .filter(move |row| self.is_in_view(row.top, row.top + CELL_SIDE, scrolled))
            .flat_map(|row| {
                let top = row.top;
                row.cells.clone().enumerate().map(move |(column, index)| {
                    let left = column as f32 * (CELL_SIDE + CELL_GAP);
                    PlacedCell { index, left, top }
                })
            })
    }

    /// A group's header stays at the top of the view while its cells show, and
    /// the next group's pushes it out.
    pub(super) fn headers_in_view(&self, scrolled: f32) -> impl Iterator<Item = PlacedHeader> {
        self.groups
            .iter()
            .enumerate()
            .filter(move |(_, group)| self.is_in_view(group.top, group.bottom, scrolled))
            .map(move |(index, group)| PlacedHeader {
                group: index,
                top: scrolled.clamp(group.top, group.bottom - HEADER_HEIGHT),
            })
    }

    fn is_in_view(&self, top: f32, bottom: f32, scrolled: f32) -> bool {
        bottom > scrolled && top < scrolled + self.viewport_height
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picker_glyphs::PICKER_GLYPH_GROUPS;

    const VIEWPORT: f32 = 60.0;

    fn rows_of_ten_two_and_three() -> PickerLayout {
        PickerLayout::new([12, 3], VIEWPORT)
    }

    fn rows(layout: &PickerLayout) -> Vec<Range<usize>> {
        layout.rows.iter().map(|row| row.cells.clone()).collect()
    }

    #[test]
    fn a_group_starts_a_new_row_however_short_the_last_one_is() {
        assert_eq!(rows(&rows_of_ten_two_and_three()), [0..10, 10..12, 12..15]);
    }

    #[test]
    fn left_and_right_run_on_through_the_rows_and_hold_at_the_ends() {
        let layout = rows_of_ten_two_and_three();
        assert_eq!(layout.destination(0, Step::Right), 1);
        assert_eq!(layout.destination(9, Step::Right), 10);
        assert_eq!(layout.destination(11, Step::Right), 12);
        assert_eq!(layout.destination(12, Step::Left), 11);
        assert_eq!(layout.destination(0, Step::Left), 0);
        assert_eq!(layout.destination(14, Step::Right), 14);
    }

    #[test]
    fn up_and_down_hold_the_column_and_take_the_last_of_a_shorter_row() {
        let layout = rows_of_ten_two_and_three();
        assert_eq!(layout.destination(1, Step::Down), 11);
        assert_eq!(layout.destination(5, Step::Down), 11);
        assert_eq!(layout.destination(11, Step::Down), 13);
        assert_eq!(layout.destination(14, Step::Up), 11);
        assert_eq!(layout.destination(3, Step::Up), 3);
        assert_eq!(layout.destination(13, Step::Down), 13);
    }

    #[test]
    fn right_then_left_is_back_where_it_started_from_every_glyph() {
        let sizes = PICKER_GLYPH_GROUPS.iter().map(|it| it.glyphs.len());
        let count: usize = sizes.clone().sum();
        let layout = PickerLayout::new(sizes, VIEWPORT);
        let laid_out: Vec<usize> = rows(&layout).into_iter().flatten().collect();
        assert_eq!(laid_out, (0..count).collect::<Vec<_>>());
        for cell in 0..count - 1 {
            let next = layout.destination(cell, Step::Right);
            assert_eq!(next, cell + 1);
            assert_eq!(layout.destination(next, Step::Left), cell);
            for step in [Step::Up, Step::Down] {
                assert!(layout.destination(cell, step) < count);
            }
        }
    }

    #[test]
    fn only_the_rows_in_view_are_placed() {
        let layout = rows_of_ten_two_and_three();
        let indexes = |scrolled| -> Vec<usize> {
            layout.cells_in_view(scrolled).map(|it| it.index).collect()
        };
        assert_eq!(indexes(0.0), (0..12).collect::<Vec<_>>());
        assert_eq!(
            indexes(layout.furthest_scroll()),
            (10..15).collect::<Vec<_>>()
        );
        let eleventh = layout.cells_in_view(0.0).last().unwrap();
        assert_eq!((eleventh.left, eleventh.top), (28.0, 56.0));
    }

    #[test]
    fn a_header_stays_at_the_top_over_its_cells_until_the_next_pushes_it_out() {
        let layout = rows_of_ten_two_and_three();
        let first_top = |scrolled| layout.headers_in_view(scrolled).next().unwrap();
        let header = |group, top| PlacedHeader { group, top };
        assert_eq!(first_top(0.0), header(0, 8.0));
        assert_eq!(first_top(30.0), header(0, 30.0));
        assert_eq!(first_top(70.0), header(0, 64.0));
        assert_eq!(first_top(84.0), header(1, 84.0));
    }

    #[test]
    fn a_glyph_is_scrolled_to_the_middle_and_a_group_to_the_top_within_the_ends() {
        let layout = PickerLayout::new([12, 40], 100.0);
        assert_eq!(layout.scroll_centring(0), 0.0);
        assert_eq!(layout.scroll_centring(25), 95.0);
        assert_eq!(layout.scroll_centring(51), layout.furthest_scroll());
        assert_eq!(layout.scroll_to_group(0), 8.0);
        assert_eq!(layout.scroll_to_group(1), 84.0);
        let short = rows_of_ten_two_and_three();
        assert_eq!(short.scroll_to_group(1), short.furthest_scroll());
    }
}
