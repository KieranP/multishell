//! The All changes tab's files flattened into the list it draws, one item a
//! header, row, fold or notice; see Docs/design/files/all-changes-tab.md.

use std::ops::Range;

use super::folds::Stretch;

/// What a file's box holds under its header.
pub(crate) enum Body {
    Stretches(Vec<Stretch>),
    Notice,
}

pub(crate) struct FileLayout {
    pub(crate) is_collapsed: bool,
    pub(crate) body: Body,
    /// Each drawn row's being a change, for the steps.
    pub(crate) is_change: Vec<bool>,
    /// Still to be read, which a step lands on whole.
    pub(crate) is_unread: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Item {
    Header {
        file: usize,
    },
    Row {
        file: usize,
        row: usize,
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
            Item::Header { file }
            | Item::Row { file, .. }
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
            is_unread: false,
        }
    }

    #[test]
    fn a_file_is_its_header_its_rows_and_folds_then_its_bottom() {
        let file = rows_layout(
            &[true, false, false, false, false, false],
            vec![Stretch::Shown(0..2), Stretch::Folded(2..6)],
        );

        let (items, stops) = items(&[file]);

        assert_eq!(
            items,
            [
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
        assert_eq!(starts(&stops), [1]);
    }

    #[test]
    fn a_collapsed_file_keeps_only_its_header_and_bottom_and_offers_no_stop() {
        let mut file = rows_layout(&[true], vec![Stretch::Shown(0..1)]);
        file.is_collapsed = true;

        let (items, stops) = items(&[file]);

        assert_eq!(items, [Item::Header { file: 0 }, Item::Bottom { file: 0 }]);
        assert!(stops.is_empty());
    }

    #[test]
    fn steps_stop_at_each_changes_first_row_across_files_and_at_an_unread_header() {
        let first = rows_layout(&[true, true, false, true], vec![Stretch::Shown(0..4)]);
        let unread = FileLayout {
            is_collapsed: false,
            body: Body::Notice,
            is_change: Vec::new(),
            is_unread: true,
        };

        let (_, stops) = items(&[first, unread]);

        assert_eq!(starts(&stops), [1, 4, 6]);
    }

    #[test]
    fn a_stop_spans_the_items_of_its_changes_rows_for_the_box() {
        let first = rows_layout(&[true, true, false, true], vec![Stretch::Shown(0..4)]);
        let unread = FileLayout {
            is_collapsed: false,
            body: Body::Notice,
            is_change: Vec::new(),
            is_unread: true,
        };

        let (_, stops) = items(&[first, unread]);

        assert_eq!(stops, [1..3, 4..5, 6..7]);
    }
}
