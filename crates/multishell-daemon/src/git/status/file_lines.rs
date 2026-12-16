//! Each changed file's lines, as `git diff --numstat -z` gives them with
//! renames off, and their sums; see Docs/design/worktrees/line-count-badge.md.

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileLines {
    Counted {
        insertions: usize,
        deletions: usize,
    },
    /// In neither the lines nor `~N`: unmerged, or past the untracked caps.
    NotCounted,
    /// No line to show, counted in `~N`: binary, mode-only, too big to read.
    Unscored,
}

/// Lines summed over files, and the files with no line to show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LineCounts {
    pub(crate) insertions: usize,
    pub(crate) deletions: usize,
    pub(crate) unscored_files: usize,
}

impl LineCounts {
    pub(crate) fn summing(lines: impl IntoIterator<Item = FileLines>) -> LineCounts {
        let mut counts = LineCounts::default();
        for file in lines {
            match file {
                FileLines::Counted {
                    insertions,
                    deletions,
                } => {
                    counts.insertions += insertions;
                    counts.deletions += deletions;
                }
                FileLines::NotCounted => {}
                FileLines::Unscored => counts.unscored_files += 1,
            }
        }
        counts
    }
}

/// `<added>\t<removed>\t<path>` a record, `-` for both on a binary file.
pub(crate) fn parse_numstat(output: &[u8]) -> HashMap<String, FileLines> {
    output
        .split(|byte| *byte == 0)
        .filter_map(numstat_record)
        .collect()
}

/// One record's path and lines; `None` for anything else.
pub(crate) fn numstat_record(record: &[u8]) -> Option<(String, FileLines)> {
    let mut fields = record.splitn(3, |byte| *byte == b'\t');
    let (Some(added), Some(removed), Some(path)) = (fields.next(), fields.next(), fields.next())
    else {
        return None;
    };
    if path.is_empty() {
        return None;
    }
    let number = |field: &[u8]| std::str::from_utf8(field).ok()?.parse::<usize>().ok();
    // Both columns are `-` on a binary file and numbers otherwise. Taking
    // anything else as zero put a file with no lines on the badge.
    let lines = match (number(added), number(removed)) {
        (Some(insertions), Some(deletions)) if insertions > 0 || deletions > 0 => {
            FileLines::Counted {
                insertions,
                deletions,
            }
        }
        (Some(_), Some(_)) => FileLines::Unscored,
        _ if added == b"-" && removed == b"-" => FileLines::Unscored,
        _ => return None,
    };
    Some((String::from_utf8_lossy(path).into_owned(), lines))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counted(insertions: usize, deletions: usize) -> FileLines {
        FileLines::Counted {
            insertions,
            deletions,
        }
    }

    #[test]
    fn each_path_keeps_its_own_insertions_and_deletions() {
        assert_eq!(
            parse_numstat(b"12\t3\tSources/App.swift\x000\t7\tREADME.md\x00"),
            HashMap::from([
                ("Sources/App.swift".to_owned(), counted(12, 3)),
                ("README.md".to_owned(), counted(0, 7)),
            ])
        );
    }

    #[test]
    fn a_binary_file_is_a_file_with_no_lines() {
        let lines = parse_numstat(b"-\t-\ticon.png\x004\t0\ta.txt\x00");
        assert_eq!(lines["icon.png"], FileLines::Unscored);
        assert_eq!(lines["a.txt"], counted(4, 0));
    }

    #[test]
    fn a_change_with_zero_on_both_sides_is_a_file_with_no_lines() {
        assert_eq!(
            parse_numstat(b"0\t0\tScripts/run.sh\x00"),
            HashMap::from([("Scripts/run.sh".to_owned(), FileLines::Unscored)])
        );
    }

    #[test]
    fn a_path_keeps_its_tabs_and_newlines() {
        assert_eq!(
            parse_numstat(b"1\t2\todd\tname\nhere.txt\x00"),
            HashMap::from([("odd\tname\nhere.txt".to_owned(), counted(1, 2))])
        );
    }

    #[test]
    fn an_odd_record_counts_nothing_at_all() {
        for record in [
            "",
            "  ",
            "x\ty\tz",
            "1",
            "1\t2",
            "\t\t",
            "1\t2\t",
            "1\t-\ta.txt",
        ] {
            assert!(
                parse_numstat(format!("{record}\0").as_bytes()).is_empty(),
                "{record}"
            );
        }
    }

    #[test]
    fn the_sums_count_lines_and_files_with_none_and_skip_the_uncounted() {
        let counts = LineCounts::summing([
            counted(3, 1),
            FileLines::Unscored,
            FileLines::NotCounted,
            counted(2, 0),
        ]);
        assert_eq!(
            counts,
            LineCounts {
                insertions: 5,
                deletions: 1,
                unscored_files: 1
            }
        );
    }
}
