use super::empty_object_enum::empty_object_enum;

/// Which way a step through a list goes; whether it wraps at an end is the
/// caller's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CycleDirection {
    Next,
    Previous,
}

empty_object_enum!(CycleDirection { Next => "next", Previous => "previous" });

/// The item one place along from the first that `is_current`, wrapping at
/// either end; `None` where none is current or it is alone.
pub fn neighbour<T>(
    items: &[T],
    direction: CycleDirection,
    is_current: impl Fn(&T) -> bool,
) -> Option<&T> {
    if items.len() < 2 {
        return None;
    }
    let index = items.iter().position(is_current)?;
    let next = match direction {
        CycleDirection::Next => (index + 1) % items.len(),
        CycleDirection::Previous => (index + items.len() - 1) % items.len(),
    };
    items.get(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_neighbour_wraps_at_both_ends_and_a_list_of_one_has_none() {
        let items = ["a", "b", "c"];
        let of = |value: &str, direction| neighbour(&items, direction, |it| *it == value).copied();
        assert_eq!(of("c", CycleDirection::Next), Some("a"));
        assert_eq!(of("a", CycleDirection::Previous), Some("c"));
        assert_eq!(of("b", CycleDirection::Next), Some("c"));
        assert_eq!(of("z", CycleDirection::Next), None);
        assert_eq!(
            neighbour(&["a"], CycleDirection::Next, |it| *it == "a"),
            None
        );
    }
}
