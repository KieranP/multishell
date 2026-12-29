//! `git status --porcelain=v2 -z --branch`: `# branch.<what> <value>` headers,
//! then a record a path, the path last, unquoted and able to hold a newline.

use multishell_core::model::settings::GitStatusIndicator;

use super::WorktreeStatus;
use crate::file_change::ChangeKind;
use crate::output_text::nul_records;

/// `1 <XY> <sub> <mH> <mI> <mW> <hH> <hI> <path>`.
const FIELDS_BEFORE_A_CHANGED_PATH: usize = 8;
/// `u <XY> <sub> <m1> <m2> <m3> <mW> <h1> <h2> <h3> <path>`.
const FIELDS_BEFORE_AN_UNMERGED_PATH: usize = 10;
const UNBORN_COMMIT: &str = "(initial)";
const DETACHED_HEAD: &str = "(detached)";

/// One path: the index's letter, the working tree's and the path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct StatusEntry {
    index_state: u8,
    work_tree_state: u8,
    pub(super) path: String,
}

impl StatusEntry {
    pub(super) fn is_untracked(&self) -> bool {
        self.index_state == b'?'
    }

    pub(super) fn is_unmerged(&self) -> bool {
        matches!(
            (self.index_state, self.work_tree_state),
            (b'U', _) | (_, b'U') | (b'A', b'A') | (b'D', b'D')
        )
    }

    pub(super) fn is_staged(&self) -> bool {
        self.index_state != b' ' && !self.is_untracked()
    }

    /// Under Staged Only the index's letter alone says what happened. A conflicted path is
    /// deleted where the incoming side deleted it, else modified.
    pub(super) fn change_kind(&self, indicator: GitStatusIndicator) -> ChangeKind {
        let is_staged_only = indicator == GitStatusIndicator::StagedOnly;
        match (self.index_state, self.work_tree_state) {
            (b'U' | b'D', b'D') => ChangeKind::Deleted,
            _ if self.is_unmerged() => ChangeKind::Modified,
            (b'A', _) if is_staged_only => ChangeKind::Added,
            (b'D', _) if is_staged_only => ChangeKind::Deleted,
            _ if is_staged_only => ChangeKind::Modified,
            (_, b'D') | (b'D', b' ') => ChangeKind::Deleted,
            // ` A` is `git add -N`: in the index with no content yet, every line new.
            (b'A', _) | (_, b'A') => ChangeKind::Added,
            _ => ChangeKind::Modified,
        }
    }

    pub(super) fn uncommitted_line(&self) -> String {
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
pub(super) fn parse(output: &[u8]) -> (WorktreeStatus, Vec<StatusEntry>) {
    let mut status = WorktreeStatus::default();
    let mut entries = Vec::new();
    for record in nul_records(output) {
        if let Some(header) = record.strip_prefix(b"# ") {
            read_header(&String::from_utf8_lossy(header), &mut status);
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

/// `HEAD`'s commit and each path's record; the other headers name the branch
/// and how it stands with its upstream, which moves no file.
pub(super) fn file_records(output: &[u8]) -> impl Iterator<Item = &[u8]> {
    nul_records(output)
        .filter(|record| !record.starts_with(b"# ") || record.starts_with(b"# branch.oid "))
}

/// Sliced by byte: a path starting with a combining mark stays its own.
fn entry(record: &[u8]) -> Option<StatusEntry> {
    let fields_before_path = match record.first()? {
        b'1' => FIELDS_BEFORE_A_CHANGED_PATH,
        b'u' => FIELDS_BEFORE_AN_UNMERGED_PATH,
        b'?' => return entry_of(*b"??", record.strip_prefix(b"? ")?),
        _ => return None,
    };
    let mut fields = record.splitn(fields_before_path + 1, |byte| *byte == b' ');
    let letters = fields.nth(1)?;
    let path = fields.nth(fields_before_path - 2)?;
    let letter = |letter: u8| if letter == b'.' { b' ' } else { letter };
    match *letters {
        [index_state, work_tree_state] => {
            entry_of([letter(index_state), letter(work_tree_state)], path)
        }
        _ => None,
    }
}

fn entry_of([index_state, work_tree_state]: [u8; 2], path: &[u8]) -> Option<StatusEntry> {
    let are_letters = index_state.is_ascii() && work_tree_state.is_ascii();
    (are_letters && !path.is_empty()).then(|| StatusEntry {
        index_state,
        work_tree_state,
        path: String::from_utf8_lossy(path).into_owned(),
    })
}

/// `branch.ab` is left out where the upstream is gone.
fn read_header(header: &str, status: &mut WorktreeStatus) {
    let Some((name, value)) = header.split_once(' ') else {
        return;
    };
    match name {
        "branch.oid" => status.is_unborn = value == UNBORN_COMMIT,
        "branch.head" => status.branch = (value != DETACHED_HEAD).then(|| value.to_owned()),
        "branch.upstream" => status.upstream = Some(value.to_owned()),
        "branch.ab" => {
            for count in value.split(' ') {
                let (side, count) = match (count.strip_prefix('+'), count.strip_prefix('-')) {
                    (Some(count), _) => (&mut status.ahead, count),
                    (None, Some(count)) => (&mut status.behind, count),
                    (None, None) => continue,
                };
                *side = count.parse().unwrap_or(0);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391";

    fn changed(letters: &str, path: &str) -> String {
        format!("1 {letters} N... 100644 100644 100644 {ID} {ID} {path}\0")
    }

    fn unmerged(letters: &str, path: &str) -> String {
        format!("u {letters} N... 100644 100644 100644 100644 {ID} {ID} {ID} {path}\0")
    }

    fn header(lines: &[&str]) -> String {
        lines.iter().map(|it| format!("# branch.{it}\0")).collect()
    }

    fn status_of(output: &str) -> WorktreeStatus {
        parse(output.as_bytes()).0
    }

    #[test]
    fn each_kind_of_change_is_counted_once() {
        let status = status_of(
            &[
                header(&["oid abc", "head main", "upstream origin/main", "ab +2 -1"]),
                changed(".M", "Sources/App.swift"),
                changed("M.", "Sources/Model.swift"),
                changed("MM", "Sources/Both.swift"),
                changed("A.", "New.swift"),
                unmerged("UU", "conflict.swift"),
                "? scratch.txt\0! target/\0".to_owned(),
            ]
            .concat(),
        );
        assert_eq!(status.changed_files, 6);
        assert_eq!(status.unstaged, 2);
        assert_eq!(status.staged, 3);
        assert_eq!(status.untracked, 1);
        assert_eq!(status.conflicted, 1);
        assert_eq!((status.ahead, status.behind), (2, 1));
        assert!(status.is_dirty());
    }

    #[test]
    fn a_clean_tree_on_its_upstream_is_clean_and_in_sync() {
        let level = ["oid abc", "head main", "upstream origin/main", "ab +0 -0"];
        assert!(status_of(&header(&level)).is_clean_and_in_sync());
    }

    #[test]
    fn ahead_only_is_not_dirty_but_not_in_sync() {
        let ahead = ["oid abc", "head feat", "upstream origin/feat", "ab +3 -0"];
        let status = status_of(&header(&ahead));
        assert!(!status.is_dirty());
        assert!(!status.is_clean_and_in_sync());
    }

    #[test]
    fn a_deleted_upstream_is_named_and_is_not_a_count() {
        let gone = header(&["oid abc", "head feat", "upstream origin/feat"]);
        let status = status_of(&(gone + &changed(".M", "a")));
        assert_eq!(status.branch.as_deref(), Some("feat"));
        assert_eq!(status.upstream.as_deref(), Some("origin/feat"));
        assert_eq!((status.ahead, status.behind), (0, 0));
        assert_eq!(status.changed_files, 1);
    }

    #[test]
    fn counts_git_was_told_not_to_make_are_none() {
        let uncounted = ["oid abc", "head main", "upstream origin/main", "ab +? -?"];
        let status = status_of(&header(&uncounted));
        assert_eq!((status.ahead, status.behind), (0, 0));
    }

    #[test]
    fn a_detached_head_names_no_branch_and_still_counts_changes() {
        let detached = header(&["oid abc", "head (detached)"]);
        let status = status_of(&(detached + &changed("A.", "a") + "? b\0"));
        assert_eq!((status.branch, status.upstream), (None, None));
        assert_eq!(
            (status.staged, status.untracked, status.changed_files),
            (1, 1, 2)
        );
    }

    #[test]
    fn a_branch_with_no_commit_yet_is_named_with_the_upstream_a_clone_gave_it() {
        let status = status_of(&header(&[
            "oid (initial)",
            "head main",
            "upstream origin/main",
        ]));
        assert!(status.is_unborn);
        assert_eq!(status.branch.as_deref(), Some("main"));
        assert_eq!(status.upstream.as_deref(), Some("origin/main"));
        assert!(!status_of(&header(&["oid abc", "head main"])).is_unborn);
    }

    #[test]
    fn a_path_keeps_its_spaces_newline_and_a_leading_combining_mark() {
        let output = [
            changed(".M", "odd\nname  of it.txt"),
            unmerged("AA", "both added.txt"),
            "? \u{301}accent.txt\0".to_owned(),
        ]
        .concat();
        let (_, entries) = parse(output.as_bytes());
        let paths: Vec<&str> = entries.iter().map(|it| it.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "odd\nname  of it.txt",
                "both added.txt",
                "\u{301}accent.txt"
            ]
        );
        let untracked: Vec<bool> = entries.iter().map(StatusEntry::is_untracked).collect();
        assert_eq!(untracked, [false, false, true]);
    }

    #[test]
    fn odd_records_never_crash_the_parser() {
        let awkward = [
            "# ",
            "#",
            "# branch.ab",
            "# branch.ab x",
            "# branch.ab +x -y",
            "# stash 3",
            "1",
            "1 .M",
            "1 .M N... 100644 100644 100644 a b ",
            "1 M N... 100644 100644 100644 a b path",
            "u UU path",
            "2 R. N... 100644 100644 100644 a b R100 new",
            "?",
            "? ",
            "\u{1F600}\u{1F600} smile",
            " ",
        ];
        for record in awkward {
            let status = status_of(&format!("{record}\0"));
            assert_eq!(status, WorktreeStatus::default(), "{record}");
        }
        let all = awkward.join("\0") + "\0? \u{540d}\u{524d}.txt";
        assert_eq!(status_of(&all).untracked, 1);
    }

    #[test]
    fn the_records_of_the_files_leave_out_the_branch_and_its_upstream() {
        let files = changed(".M", "a") + "? b\0";
        let output = |headers: &[&str]| header(headers) + &files;
        let level = output(&["oid abc", "head main", "upstream origin/main", "ab +0 -0"]);
        let behind = output(&["oid abc", "head feat", "upstream origin/feat", "ab +0 -3"]);
        let moved = output(&["oid def", "head main", "upstream origin/main", "ab +0 -0"]);
        let of = |output: &str| -> Vec<Vec<u8>> {
            let records = file_records(output.as_bytes());
            records.map(<[u8]>::to_vec).collect()
        };

        assert_eq!(of(&level).len(), 3);
        assert_eq!(of(&level), of(&behind));
        assert_ne!(of(&level), of(&moved));
    }

    #[test]
    fn a_conflict_the_incoming_side_deleted_is_deleted_and_any_other_modified() {
        let kinds = |letters: &[u8; 2]| {
            let entry = StatusEntry {
                index_state: letters[0],
                work_tree_state: letters[1],
                path: "a".to_owned(),
            };
            [
                GitStatusIndicator::StagedAndUnstaged,
                GitStatusIndicator::StagedOnly,
            ]
            .map(|it| entry.change_kind(it))
        };
        assert_eq!(kinds(b"UD"), [ChangeKind::Deleted; 2]);
        assert_eq!(kinds(b"DD"), [ChangeKind::Deleted; 2]);
        for letters in [b"DU", b"UU", b"AA", b"AU", b"UA"] {
            assert_eq!(kinds(letters), [ChangeKind::Modified; 2], "{letters:?}");
        }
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
