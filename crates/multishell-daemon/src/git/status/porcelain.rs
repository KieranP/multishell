//! `git status --porcelain=v1 -z --branch`: `## <branch>...`, then `XY <path>`
//! records, a path unquoted and able to hold a newline.

use super::WorktreeStatus;

/// How git says a branch has no commits yet; the second is its wording before
/// 2.19. English in `--porcelain` whatever the locale, checked on 2.55.
const UNBORN_PREFIXES: [&str; 2] = ["No commits yet on ", "Initial commit on "];

/// One path: the index's letter, the working tree's and the path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StatusEntry {
    pub(crate) index_state: u8,
    pub(crate) work_tree_state: u8,
    pub(crate) path: String,
}

impl StatusEntry {
    pub(crate) fn is_untracked(&self) -> bool {
        self.index_state == b'?'
    }

    pub(crate) fn is_unmerged(&self) -> bool {
        matches!(
            (self.index_state, self.work_tree_state),
            (b'U', _) | (_, b'U') | (b'A', b'A') | (b'D', b'D')
        )
    }

    pub(crate) fn is_staged(&self) -> bool {
        self.index_state != b' ' && !self.is_untracked()
    }

    pub(crate) fn uncommitted_line(&self) -> String {
        let letters = if self.is_untracked() {
            "?".to_owned()
        } else {
            [self.index_state, self.work_tree_state]
                .map(char::from)
                .iter()
                .collect()
        };
        format!("{} {}", letters.trim(), self.path)
    }
}

/// The counts the records give, and the records; lines are counted elsewhere.
pub(crate) fn parse(output: &[u8]) -> (WorktreeStatus, Vec<StatusEntry>) {
    let mut status = WorktreeStatus::default();
    let mut entries = Vec::new();
    for record in output.split(|byte| *byte == 0).filter(|it| !it.is_empty()) {
        if let Some(header) = record.strip_prefix(b"## ") {
            read_branch_line(&String::from_utf8_lossy(header), &mut status);
            continue;
        }
        let Some(entry) = entry(record) else { continue };
        if entry.is_untracked() {
            status.untracked += 1;
        } else if entry.is_unmerged() {
            status.conflicted += 1;
        } else {
            status.staged += usize::from(entry.index_state != b' ');
            status.unstaged += usize::from(entry.work_tree_state != b' ');
        }
        status.changed_files += 1;
        entries.push(entry);
    }
    (status, entries)
}

/// Sliced by byte: a path starting with a combining mark stays its own.
fn entry(record: &[u8]) -> Option<StatusEntry> {
    if record.len() <= 3 || record[2] != b' ' {
        return None;
    }
    let (index_state, work_tree_state) = (record[0], record[1]);
    if !index_state.is_ascii() || !work_tree_state.is_ascii() || &record[..2] == b"!!" {
        return None;
    }
    Some(StatusEntry {
        index_state,
        work_tree_state,
        path: String::from_utf8_lossy(&record[3..]).into_owned(),
    })
}

/// `main...origin/main [ahead 1]`, `main`, `HEAD (no branch)`,
/// `No commits yet on main`, `No commits yet on main...origin/main`.
fn read_branch_line(line: &str, status: &mut WorktreeStatus) {
    let header = line.split('[').next().unwrap_or_default().trim();
    if !header.starts_with("HEAD (") {
        // The upstream goes first: a clone of an empty repository has one from
        // clone time, and reads `No commits yet on main...origin/main`.
        let mut name = header;
        if let Some((branch, upstream)) = header.split_once("...") {
            status.upstream = Some(upstream.to_owned());
            name = branch;
        }
        if let Some(branch) = UNBORN_PREFIXES
            .iter()
            .find_map(|prefix| name.strip_prefix(prefix))
        {
            name = branch;
            status.is_unborn = true;
        }
        status.branch = (!name.is_empty()).then(|| name.to_owned());
    }
    let (Some(open), Some(close)) = (line.rfind('['), line.rfind(']')) else {
        return;
    };
    if open > close {
        return;
    }
    for part in line[open + 1..close].split(',') {
        let words: Vec<&str> = part.split_whitespace().collect();
        let [word, count] = words.as_slice() else {
            continue;
        };
        let Ok(count) = count.parse() else { continue };
        match *word {
            "ahead" => status.ahead = count,
            "behind" => status.behind = count,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zero_terminated(text: &str) -> Vec<u8> {
        text.replace('\n', "\0").into_bytes()
    }

    fn status_of(text: &str) -> WorktreeStatus {
        parse(&zero_terminated(text)).0
    }

    #[test]
    fn each_kind_of_change_is_counted_once() {
        let status = status_of(
            "## main...origin/main [ahead 2, behind 1]\n M Sources/App.swift\n\
             M  Sources/Model.swift\nMM Sources/Both.swift\nA  New.swift\n?? scratch.txt\n\
             !! .build/\nUU conflict.swift\nR  old.swift -> new.swift\n",
        );
        assert_eq!(status.changed_files, 7);
        assert_eq!(status.unstaged, 2);
        assert_eq!(status.staged, 4);
        assert_eq!(status.untracked, 1);
        assert_eq!(status.conflicted, 1);
        assert_eq!((status.ahead, status.behind), (2, 1));
        assert!(status.is_dirty());
    }

    #[test]
    fn a_clean_tree_on_its_upstream_is_clean_and_in_sync() {
        assert!(status_of("## main...origin/main\n").is_clean_and_in_sync());
    }

    #[test]
    fn a_branch_starting_with_a_combining_mark_is_read_as_the_branch_not_a_change() {
        let clean = status_of("## \u{301}feat\n");
        assert_eq!(clean.branch.as_deref(), Some("\u{301}feat"));
        assert!(!clean.is_dirty());
        let unborn = status_of("## No commits yet on \u{301}feat\n");
        assert!(unborn.is_unborn);
        assert_eq!(unborn.branch.as_deref(), Some("\u{301}feat"));
    }

    #[test]
    fn an_upstream_starting_with_a_combining_mark_is_split_from_the_branch() {
        let status = status_of("## feature...\u{301}base [ahead 1]\n");
        assert_eq!(status.branch.as_deref(), Some("feature"));
        assert_eq!(status.upstream.as_deref(), Some("\u{301}base"));
        assert_eq!(status.ahead, 1);
    }

    #[test]
    fn ahead_only_is_not_dirty_but_not_in_sync() {
        let status = status_of("## feat...origin/feat [ahead 3]\n");
        assert!(!status.is_dirty());
        assert!(!status.is_clean_and_in_sync());
    }

    #[test]
    fn a_header_with_no_upstream_still_reads_the_changes_under_it() {
        assert_eq!(status_of("## HEAD (no branch)\n?? a\n").untracked, 1);
        assert!(status_of("## No commits yet on main\n").is_unborn);
    }

    #[test]
    fn a_deleted_upstream_is_not_a_count() {
        let status = status_of("## feat...origin/feat [gone]\n M a\n");
        assert_eq!(status.branch.as_deref(), Some("feat"));
        assert_eq!((status.ahead, status.behind), (0, 0));
        assert_eq!(status.changed_files, 1);
    }

    #[test]
    fn a_detached_head_still_counts_changes() {
        let status = status_of("## HEAD (no branch)\nA  a\n?? b\n");
        assert_eq!(status.branch, None);
        assert_eq!(
            (status.staged, status.untracked, status.changed_files),
            (1, 1, 2)
        );
    }

    #[test]
    fn odd_lines_never_crash_the_parser() {
        let awkward = [
            "## ",
            "##",
            "#",
            "M",
            " ",
            "",
            "## [",
            "## ]",
            "## a...b [ahead x]",
            "## a [ahead]",
            "?? 名前.txt",
            "\u{1F600}\u{1F600} smile",
            "R  a -> b -> c",
            "## HEAD (",
            "## a ] [",
        ];
        for line in awkward {
            let status = parse(format!("{line}\0").as_bytes()).0;
            assert_eq!((status.ahead, status.behind), (0, 0), "{line}");
        }
        assert_eq!(parse(awkward.join("\0").as_bytes()).0.untracked, 1);
    }

    #[test]
    fn the_branch_name_is_extracted_from_every_header_shape() {
        let branch = |text| status_of(text).branch;
        assert_eq!(
            branch("## main...origin/main [ahead 2]\n").as_deref(),
            Some("main")
        );
        assert_eq!(branch("## feat/tabs\n").as_deref(), Some("feat/tabs"));
        assert_eq!(branch("## HEAD (no branch)\n"), None);
        assert_eq!(
            branch("## No commits yet on trunk\n").as_deref(),
            Some("trunk")
        );
    }

    #[test]
    fn an_unborn_branch_with_an_upstream_is_named_without_it() {
        let branch = |text| status_of(text).branch;
        assert_eq!(
            branch("## No commits yet on main...origin/main [gone]\n").as_deref(),
            Some("main")
        );
        assert_eq!(
            branch("## Initial commit on main...origin/main\n").as_deref(),
            Some("main")
        );
    }

    #[test]
    fn a_path_keeps_its_newline_and_a_leading_combining_mark() {
        let (_, entries) = parse("## main\0 M odd\nname.txt\0?? \u{301}accent.txt\0".as_bytes());
        let paths: Vec<&str> = entries.iter().map(|it| it.path.as_str()).collect();
        assert_eq!(paths, ["odd\nname.txt", "\u{301}accent.txt"]);
        let untracked: Vec<bool> = entries.iter().map(StatusEntry::is_untracked).collect();
        assert_eq!(untracked, [false, true]);
    }

    #[test]
    fn the_branch_line_names_its_upstream_or_none() {
        assert_eq!(
            status_of("## main...origin/main [behind 1]\n")
                .upstream
                .as_deref(),
            Some("origin/main")
        );
        assert_eq!(status_of("## main\n").upstream, None);
        assert_eq!(
            status_of("## No commits yet on main...origin/main\n")
                .upstream
                .as_deref(),
            Some("origin/main")
        );
    }

    #[test]
    fn an_unmerged_pair_is_a_conflict_and_an_index_letter_is_staged() {
        let entry = |letters: &[u8; 2]| StatusEntry {
            index_state: letters[0],
            work_tree_state: letters[1],
            path: "a".to_owned(),
        };
        assert!(entry(b"AA").is_unmerged() && entry(b"DU").is_unmerged());
        assert!(!entry(b"AM").is_unmerged());
        assert!(!entry(b" M").is_staged() && entry(b"M ").is_staged());
        assert!(!entry(b"??").is_staged());
    }
}
