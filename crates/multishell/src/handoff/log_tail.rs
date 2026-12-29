//! The end of a log or a report as a note quotes it: where it failed is at the
//! end, and a whole build log is not for an agent's context.

const LINES_QUOTED: usize = 80;

pub(crate) struct LogTail<'a> {
    pub(crate) lines: Vec<&'a str>,
    /// How many lines came before them.
    pub(crate) cut_lines: usize,
}

/// The blank lines at its end are no part of it.
pub(crate) fn log_tail(text: &str) -> LogTail<'_> {
    let text = text.trim_end();
    if text.is_empty() {
        return LogTail {
            lines: Vec::new(),
            cut_lines: 0,
        };
    }
    let count = text.split('\n').count();
    let cut_lines = count.saturating_sub(LINES_QUOTED);
    LogTail {
        lines: text.split('\n').skip(cut_lines).collect(),
        cut_lines,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_keeps_its_last_lines_and_counts_those_before_them() {
        let lines: Vec<String> = (1..=83).map(|it| format!("line {it}")).collect();

        let long = lines.join("\n") + "\n \n\n";
        let tail = log_tail(&long);

        assert_eq!(tail.lines, &lines[3..]);
        assert_eq!(tail.cut_lines, 3);
    }

    #[test]
    fn a_short_text_is_whole_and_a_blank_one_is_nothing() {
        let tail = log_tail("\n  first\n\nlast\n");
        assert_eq!(tail.lines, ["", "  first", "", "last"]);
        assert_eq!(tail.cut_lines, 0);

        assert!(log_tail(" \n\n").lines.is_empty());
    }
}
