//! The order a debug table's rows go in: by one column, one way or the other.

use std::cmp::Ordering;

use multishell_core::shared::finder_order::finder_order;

use crate::words::t;

/// A column a header sorts the rows by.
pub(super) trait SortColumn: Copy + PartialEq {
    /// Text reads A to Z first, a figure largest first: the end worth reading.
    fn sorts_ascending_first(self) -> bool;
    /// What the table's caption says it is sorted by.
    fn sort_title(self) -> String;
}

/// One column only ever gives one of them.
pub(super) enum SortKey {
    Number(f64),
    Text(String),
}

pub(super) trait SortedRow<C> {
    /// What ties go by, so a redraw keeps the order.
    fn sort_name(&self) -> String;
    /// `None` where the row has no reading under the column.
    fn sort_key(&self, column: C) -> Option<SortKey>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TableSort<C> {
    pub(super) column: C,
    pub(super) is_ascending: bool,
}

impl<C: SortColumn> TableSort<C> {
    pub(super) fn by(column: C) -> TableSort<C> {
        TableSort {
            column,
            is_ascending: column.sorts_ascending_first(),
        }
    }

    /// A second click on the sorted column turns it round.
    pub(super) fn selecting(self, column: C) -> TableSort<C> {
        if column == self.column {
            return TableSort {
                column,
                is_ascending: !self.is_ascending,
            };
        }
        TableSort::by(column)
    }

    /// A heading to a screen reader, saying which way where it is the sorted one.
    pub(super) fn spoken_heading(self, title: &str, column: C) -> String {
        if column != self.column {
            return title.to_owned();
        }
        let direction = if self.is_ascending {
            t!("spoken-sorted-ascending")
        } else {
            t!("spoken-sorted-descending")
        };
        t!("spoken-named", first = title, second = direction)
    }

    /// A row with no reading goes last either way.
    pub(super) fn sort<R: SortedRow<C>>(self, rows: &mut [R]) {
        rows.sort_by(|a, b| {
            let order = match (a.sort_key(self.column), b.sort_key(self.column)) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) if self.is_ascending => a.order(&b),
                (Some(a), Some(b)) => b.order(&a),
            };
            order.then_with(|| a.sort_name().cmp(&b.sort_name()))
        });
    }
}

impl SortKey {
    fn order(&self, other: &SortKey) -> Ordering {
        match (self, other) {
            (SortKey::Number(a), SortKey::Number(b)) => a.total_cmp(b),
            (SortKey::Text(a), SortKey::Text(b)) => finder_order(a, b),
            (SortKey::Number(_), SortKey::Text(_)) => Ordering::Less,
            (SortKey::Text(_), SortKey::Number(_)) => Ordering::Greater,
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Column {
        Name,
        Size,
    }

    struct Row(&'static str, Option<f64>);

    impl SortColumn for Column {
        fn sorts_ascending_first(self) -> bool {
            self == Column::Name
        }

        fn sort_title(self) -> String {
            format!("{self:?}")
        }
    }

    impl SortedRow<Column> for Row {
        fn sort_name(&self) -> String {
            self.0.to_owned()
        }

        fn sort_key(&self, column: Column) -> Option<SortKey> {
            match column {
                Column::Name => Some(SortKey::Text(self.0.to_owned())),
                Column::Size => self.1.map(SortKey::Number),
            }
        }
    }

    fn names(sort: TableSort<Column>, mut rows: Vec<Row>) -> Vec<&'static str> {
        sort.sort(&mut rows);
        rows.iter().map(|row| row.0).collect()
    }

    #[test]
    fn a_second_click_on_the_sorted_column_turns_it_round_and_another_starts_its_own_way() {
        let by_size = TableSort::by(Column::Size);
        assert!(!by_size.is_ascending);
        assert!(by_size.selecting(Column::Size).is_ascending);
        assert!(by_size.selecting(Column::Name).is_ascending);
    }

    #[test]
    fn a_heading_says_which_way_its_table_is_sorted_only_where_it_is_sorted_by_it() {
        let by_size = TableSort::by(Column::Size);
        let heading = |sort: TableSort<Column>| sort.spoken_heading("Size", Column::Size);
        assert_eq!(heading(by_size), "Size, sorted descending");
        let turned = by_size.selecting(Column::Size);
        assert_eq!(heading(turned), "Size, sorted ascending");
        assert_eq!(heading(by_size.selecting(Column::Name)), "Size");
    }

    #[test]
    fn a_row_with_no_reading_goes_last_whichever_way_the_column_runs() {
        let rows = || {
            vec![
                Row("none", None),
                Row("small", Some(1.0)),
                Row("large", Some(2.0)),
            ]
        };
        let down = TableSort::by(Column::Size);
        assert_eq!(names(down, rows()), ["large", "small", "none"]);
        let up = down.selecting(Column::Size);
        assert_eq!(names(up, rows()), ["small", "large", "none"]);
    }

    #[test]
    fn ties_go_by_name_and_names_read_a_to_z_whatever_their_case() {
        let tied = vec![Row("b", Some(1.0)), Row("a", Some(1.0))];
        assert_eq!(names(TableSort::by(Column::Size), tied), ["a", "b"]);
        let named = vec![Row("Zed", None), Row("acme", None)];
        assert_eq!(names(TableSort::by(Column::Name), named), ["acme", "Zed"]);
    }
}
