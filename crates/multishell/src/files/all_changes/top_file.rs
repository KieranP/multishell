//! The file at the top of the All changes tab's list, and its header held over
//! the rows once its own has scrolled past; see Docs/design/files/all-changes-tab.md.

use super::items::Item;

/// The file whose header is held, and how far the next file's header, scrolling
/// up into it, pushes it out of the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StickyHeader {
    pub(crate) file: usize,
    pub(crate) pushed_up: f32,
    /// Part of the file's own header is still in the list, under this one.
    pub(crate) covers_its_own: bool,
}

impl StickyHeader {
    /// Pushed up, it reaches under the bar, and a click meant for the next
    /// header or the bar would land on it.
    pub(crate) fn takes_clicks(&self) -> bool {
        self.pushed_up <= 0.0
    }
}

/// The first item of the file after the one `top` is in.
pub(crate) fn next_file_start(items: &[Item], top: usize) -> Option<usize> {
    let file = items.get(top)?.file();
    items
        .iter()
        .skip(top)
        .position(|item| item.file() != file)
        .map(|found| top + found)
}

/// The top file's header, held over the rows unless its own sits whole at the
/// top or under the gap above the first file. `next_header_top` is how far below the list's top the next file starts.
pub(crate) fn sticky_header(
    items: &[Item],
    top: usize,
    offset_in_top: f32,
    next_header_top: Option<f32>,
    header_height: f32,
) -> Option<StickyHeader> {
    let item = items.get(top)?;
    match item {
        Item::TopGap => return None,
        Item::Header { .. } if offset_in_top <= 0.0 => return None,
        _ => {}
    }
    let pushed_up = next_header_top.map_or(0.0, |next| (header_height - next).max(0.0));
    Some(StickyHeader {
        file: item.file(),
        pushed_up,
        covers_its_own: matches!(item, Item::Header { .. }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: f32 = 28.0;

    fn two_files() -> Vec<Item> {
        vec![
            Item::Header { file: 0 },
            Item::Row { file: 0, row: 0 },
            Item::Row { file: 0, row: 1 },
            Item::Bottom { file: 0 },
            Item::Header { file: 1 },
            Item::Row { file: 1, row: 0 },
            Item::Bottom { file: 1 },
        ]
    }

    #[test]
    fn a_header_whole_at_the_top_or_under_the_gap_holds_no_copy_over_the_rows() {
        assert_eq!(sticky_header(&two_files(), 0, 0.0, None, HEADER), None);
        let under_the_gap = [vec![Item::TopGap], two_files()].concat();
        assert_eq!(sticky_header(&under_the_gap, 0, 4.0, None, HEADER), None);
    }

    #[test]
    fn a_header_part_scrolled_past_is_held_at_the_top() {
        let held = sticky_header(&two_files(), 0, 5.0, Some(200.0), HEADER);

        assert_eq!(
            held,
            Some(StickyHeader {
                file: 0,
                pushed_up: 0.0,
                covers_its_own: true,
            })
        );
    }

    #[test]
    fn the_top_files_header_is_held_while_its_rows_are_at_the_top() {
        let held = sticky_header(&two_files(), 2, 0.0, None, HEADER);

        assert_eq!(held.map(|held| held.file), Some(0));
        assert!(held.is_some_and(|held| held.takes_clicks() && !held.covers_its_own));
    }

    #[test]
    fn the_next_header_pushes_the_held_one_up_and_it_then_takes_no_clicks() {
        let held = sticky_header(&two_files(), 3, 0.0, Some(10.0), HEADER);

        assert_eq!(held.map(|held| held.pushed_up), Some(18.0));
        assert!(held.is_some_and(|held| !held.takes_clicks()));
    }

    #[test]
    fn the_next_file_starts_at_its_header() {
        assert_eq!(next_file_start(&two_files(), 1), Some(4));
        assert_eq!(next_file_start(&two_files(), 5), None);
    }
}
