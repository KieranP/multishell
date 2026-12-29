//! The line and column a program prints after a file's name, as in `main.rs:12:5`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrintedPosition {
    /// The bytes of the name before it.
    pub name_length: usize,
    /// From one; `None` for a number no file has that many lines of.
    pub line: Option<usize>,
    pub column: Option<usize>,
}

/// The first `:` and number in `printed`. `rg` follows them with the line it
/// matched, as in `main.rs:12:fn`.
pub fn printed_position(printed: &[u8]) -> Option<PrintedPosition> {
    let colons = printed.iter().enumerate().filter(|(_, it)| **it == b':');
    colons.map(|(colon, _)| colon).find_map(|colon| {
        let mut numbers = printed.get(colon + 1..)?.split(|it| *it == b':');
        let line = numbers.next().filter(|it| is_number(it))?;
        let line = counted_from_one(line);
        let column = numbers.next().filter(|it| is_number(it));
        Some(PrintedPosition {
            name_length: colon,
            line,
            column: line.and(column).and_then(counted_from_one),
        })
    })
}

fn is_number(text: &[u8]) -> bool {
    !text.is_empty() && text.iter().all(u8::is_ascii_digit)
}

fn counted_from_one(number: &[u8]) -> Option<usize> {
    let number = std::str::from_utf8(number).ok()?.parse().ok()?;
    (number > 0).then_some(number)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(printed: &str) -> Option<(&str, Option<usize>, Option<usize>)> {
        let position = printed_position(printed.as_bytes())?;
        let name = &printed[..position.name_length];
        Some((name, position.line, position.column))
    }

    #[test]
    fn a_line_and_a_column_are_read_up_to_the_text_a_search_prints_after_them() {
        assert_eq!(read("a.rs:12"), Some(("a.rs", Some(12), None)));
        assert_eq!(read("a.rs:12:5"), Some(("a.rs", Some(12), Some(5))));
        assert_eq!(read("a.rs:12:fn"), Some(("a.rs", Some(12), None)));
        assert_eq!(read("a.rs:12:5:fn"), Some(("a.rs", Some(12), Some(5))));
        assert_eq!(read("a:b.rs:3"), Some(("a:b.rs", Some(3), None)));
    }

    #[test]
    fn a_name_with_no_number_after_it_has_no_position() {
        for printed in ["", "a.rs", "a.rs:", "a.rs:x", "a.rs:12x"] {
            assert_eq!(read(printed), None, "{printed}");
        }
    }

    #[test]
    fn a_line_no_file_has_is_cut_off_the_name_and_named_as_none() {
        assert_eq!(read("a.rs:0:5"), Some(("a.rs", None, None)));
        let beyond_any = format!("a.rs:{}", "9".repeat(40));
        assert_eq!(read(&beyond_any), Some(("a.rs", None, None)));
    }
}
