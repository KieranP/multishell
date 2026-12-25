//! The All changes tab's files flattened into the list it draws, one item a
//! header, row, fold or notice; see docs/design/files/all-changes-tab.md.

use std::collections::BTreeSet;
use std::ops::Range;

use super::folds::Stretch;

/// What a file's box holds under its header.
pub(crate) enum Body {
    Stretches(Vec<Stretch>),
    Notice,
}

pub(super) struct FileLayout {
    pub(crate) is_collapsed: bool,
    pub(crate) body: Body,
    /// Each drawn row's being a change, for the steps.
    pub(crate) is_change: Vec<bool>,
    /// The drawn rows review cards open under.
    pub(crate) rows_with_cards: BTreeSet<usize>,
    /// Still to be read, which a step lands on whole.
    pub(crate) is_unread: bool,
}

/// Where an item stands in the list drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ItemIndex(pub(crate) usize);

impl From<ItemIndex> for usize {
    fn from(index: ItemIndex) -> usize {
        index.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Item {
    /// Above the first file's box, scrolling away with it.
    TopGap,
    Header {
        file: usize,
    },
    Row {
        file: usize,
        row: usize,
    },
    /// The review cards under a row, side by side in a split.
    Cards {
        file: usize,
        after_row: usize,
    },
    Fold {
        file: usize,
        rows: Range<usize>,
    },
    Notice {
        file: usize,
    },
    /// The box's bottom edge and the gap under it.
    Bottom {
        file: usize,
    },
}

impl Item {
    pub(crate) fn file(&self) -> usize {
        match self {
            Item::TopGap => 0,
            Item::Header { file }
            | Item::Row { file, .. }
            | Item::Cards { file, .. }
            | Item::Fold { file, .. }
            | Item::Notice { file }
            | Item::Bottom { file } => *file,
        }
    }
}

/// The items, and each step's stop: the items of a change's rows, which the
/// view boxes, or the header of a file still to be read.
pub(crate) fn items(files: &[FileLayout]) -> (Vec<Item>, Vec<Range<usize>>) {
    let mut items = Vec::new();
    let mut stops = Vec::new();
    if !files.is_empty() {
        items.push(Item::TopGap);
    }
    for (file, layout) in files.iter().enumerate() {
        if layout.is_unread && !layout.is_collapsed {
            stops.push(items.len()..items.len() + 1);
        }
        items.push(Item::Header { file });
        if !layout.is_collapsed {
            match &layout.body {
                Body::Notice => items.push(Item::Notice { file }),
                Body::Stretches(stretches) => {
                    for stretch in stretches {
                        match stretch {
                            Stretch::Shown(rows) => {
                                for row in rows.clone() {
                                    let is_change = layout.is_change.get(row) == Some(&true);
                                    let starts_change = is_change
                                        && (row == rows.start
                                            || layout.is_change.get(row - 1) != Some(&true));
                                    if starts_change {
                                        stops.push(items.len()..items.len() + 1);
                                    } else if is_change && let Some(stop) = stops.last_mut() {
                                        stop.end = items.len() + 1;
                                    }
                                    items.push(Item::Row { file, row });
                                    if layout.rows_with_cards.contains(&row) {
                                        items.push(Item::Cards {
                                            file,
                                            after_row: row,
                                        });
                                    }
                                }
                            }
                            Stretch::Folded(rows) => items.push(Item::Fold {
                                file,
                                rows: rows.clone(),
                            }),
                        }
                    }
                }
            }
        }
        items.push(Item::Bottom { file });
    }
    (items, stops)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn starts(stops: &[Range<usize>]) -> Vec<usize> {
        stops.iter().map(|stop| stop.start).collect()
    }

    fn rows_layout(is_change: &[bool], stretches: Vec<Stretch>) -> FileLayout {
        FileLayout {
            is_collapsed: false,
            body: Body::Stretches(stretches),
            is_change: is_change.to_vec(),
            rows_with_cards: BTreeSet::new(),
            is_unread: false,
        }
    }

    #[test]
    fn the_first_file_has_a_gap_above_its_header_its_rows_and_folds_then_its_bottom() {
        let file = rows_layout(
            &[true, false, false, false, false, false],
            vec![Stretch::Shown(0..2), Stretch::Folded(2..6)],
        );

        let (items, stops) = items(&[file]);

        assert_eq!(
            items,
            [
                Item::TopGap,
                Item::Header { file: 0 },
                Item::Row { file: 0, row: 0 },
                Item::Row { file: 0, row: 1 },
                Item::Fold {
                    file: 0,
                    rows: 2..6
                },
                Item::Bottom { file: 0 },
            ]
        );
        assert_eq!(starts(&stops), [2]);
    }

    #[test]
    fn cards_follow_their_row_and_stay_inside_its_changes_stop() {
        let mut file = rows_layout(&[true, true, false], vec![Stretch::Shown(0..3)]);
        file.rows_with_cards = BTreeSet::from([0, 2]);

        let (items, stops) = items(&[file]);

        let cards = |after_row| Item::Cards { file: 0, after_row };
        assert_eq!(items[2..5], [row(0), cards(0), row(1)]);
        assert_eq!(items[5..7], [row(2), cards(2)]);
        assert_eq!(stops.first(), Some(&(2..5)));
    }

    fn row(row: usize) -> Item {
        Item::Row { file: 0, row }
    }

    #[test]
    fn a_collapsed_file_keeps_only_its_header_and_bottom_and_offers_no_stop() {
        let mut file = rows_layout(&[true], vec![Stretch::Shown(0..1)]);
        file.is_collapsed = true;

        let (items, stops) = items(&[file]);

        assert_eq!(
            items,
            [
                Item::TopGap,
                Item::Header { file: 0 },
                Item::Bottom { file: 0 }
            ]
        );
        assert!(stops.is_empty());
    }

    #[test]
    fn steps_stop_at_each_changes_first_row_across_files_and_at_an_unread_header() {
        let first = rows_layout(&[true, true, false, true], vec![Stretch::Shown(0..4)]);
        let unread = FileLayout {
            is_collapsed: false,
            body: Body::Notice,
            is_change: Vec::new(),
            rows_with_cards: BTreeSet::new(),
            is_unread: true,
        };

        let (_, stops) = items(&[first, unread]);

        assert_eq!(starts(&stops), [2, 5, 7]);
    }

    #[test]
    fn a_stop_spans_the_items_of_its_changes_rows_for_the_box() {
        let first = rows_layout(&[true, true, false, true], vec![Stretch::Shown(0..4)]);
        let unread = FileLayout {
            is_collapsed: false,
            body: Body::Notice,
            is_change: Vec::new(),
            rows_with_cards: BTreeSet::new(),
            is_unread: true,
        };

        let (_, stops) = items(&[first, unread]);

        assert_eq!(stops, [2..4, 5..6, 7..8]);
    }
}
