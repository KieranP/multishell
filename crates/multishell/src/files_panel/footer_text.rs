//! What the Files panel's footer says of the changes listed and of what it
//! left out. See Docs/design/files/panel.md.

use multishell_core::model::settings::ChangeScope;
use multishell_daemon::{FileListing, ListedComparison, TRACKED_PATH_LIMIT};

use super::file_tree::FileTreeChanges;
use crate::git_state::line_count_words;
use crate::words::t;

/// The words, then the line totals drawn coloured after them, then the rest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FooterText {
    pub(crate) changes: String,
    pub(crate) totals: Option<(usize, usize)>,
    /// What the list left out, parted from the changes with a dot.
    pub(crate) omissions: Option<String>,
}

impl FooterText {
    /// All of it as one line, for a footer too narrow to show it.
    pub(crate) fn whole(&self) -> String {
        let totals = self.totals.map(|(insertions, deletions)| {
            let (inserted, deleted) = line_count_words(insertions, deletions);
            format!("{inserted} {deleted}")
        });
        let parts = [Some(self.changes.clone()), totals, self.omissions.clone()];
        parts.into_iter().flatten().collect::<Vec<_>>().join(" ")
    }
}

/// Where the listing read stands.
pub(crate) enum ListingRead<'a> {
    Unread,
    /// The branch's changes could not be read.
    Failed,
    Read(&'a FileListing, &'a FileTreeChanges),
}

/// `base` is the base branch's short name, `None` where none is known.
pub(crate) fn footer_text(
    read: ListingRead<'_>,
    scope: ChangeScope,
    base: Option<&str>,
) -> FooterText {
    let on_branch = scope == ChangeScope::Branch;
    let said = |changes: String| FooterText {
        changes,
        ..FooterText::default()
    };
    if on_branch && base.is_none() {
        return said(t!("files-panel-no-base-branch"));
    }
    let base = base.unwrap_or_default().to_owned();
    let (listing, changes) = match read {
        ListingRead::Unread => return FooterText::default(),
        ListingRead::Failed if on_branch => {
            return said(t!("files-panel-changes-unreadable", base = base));
        }
        ListingRead::Failed => return FooterText::default(),
        ListingRead::Read(listing, changes) => (listing, changes),
    };
    if on_branch && listing.comparison == Some(ListedComparison::Branch { merge_base: None }) {
        return said(t!("files-panel-no-shared-history", base = base));
    }
    let count = changes.count();
    let (text, totals) = match (count, on_branch) {
        (0, false) => (t!("files-panel-no-changed-files"), None),
        (0, true) => (t!("files-panel-no-changes-since", base = base), None),
        (count, _) => (
            t!("files-panel-changed-files", count = count),
            Some(changes.line_totals()),
        ),
    };
    FooterText {
        omissions: omissions(listing).map(|text| t!("files-panel-left-out", omissions = text)),
        changes: text,
        totals,
    }
}

/// The new files past those listed, and the tracked files past the cap.
fn omissions(listing: &FileListing) -> Option<String> {
    let unlisted = listing
        .untracked_count
        .saturating_sub(listing.untracked.len());
    let mut parts = Vec::new();
    if unlisted > 0 {
        parts.push(t!("files-panel-more-new-files", count = unlisted));
    }
    if listing.is_tracked_capped {
        parts.push(t!("files-panel-tracked-cap", count = TRACKED_PATH_LIMIT));
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

#[cfg(test)]
mod tests {
    use multishell_daemon::{ChangeKind, FileChange, FileLines};

    use super::*;

    fn listing(changes: Vec<FileChange>, comparison: ListedComparison) -> FileListing {
        FileListing {
            changes,
            comparison: Some(comparison),
            ..FileListing::default()
        }
    }

    fn added(insertions: usize) -> FileChange {
        FileChange {
            path: "new.txt".to_owned(),
            kind: ChangeKind::Added,
            lines: FileLines::Counted {
                insertions,
                deletions: 0,
            },
        }
    }

    fn footer(listing: &FileListing, scope: ChangeScope, base: Option<&str>) -> FooterText {
        let changes = FileTreeChanges::new(&listing.changes);
        footer_text(ListingRead::Read(listing, &changes), scope, base)
    }

    #[test]
    fn what_the_panel_left_out_is_parted_from_the_changes_with_a_dot() {
        let mut capped = listing(vec![], ListedComparison::Head);
        capped.is_tracked_capped = true;

        let text = footer(&capped, ChangeScope::Modified, None);

        assert_eq!(text.changes, "No changed files");
        assert_eq!(
            text.omissions.as_deref(),
            Some("· Listing stops at 200000 tracked files.")
        );
    }

    #[test]
    fn the_whole_text_runs_the_changes_their_totals_and_what_was_left_out_together() {
        let mut capped = listing(vec![added(3)], ListedComparison::Head);
        capped.is_tracked_capped = true;

        let text = footer(&capped, ChangeScope::Modified, None);

        assert_eq!(
            text.whole(),
            "1 changed file · +3 \u{2212}0 · Listing stops at 200000 tracked files."
        );
        assert_eq!(FooterText::default().whole(), "");
    }

    #[test]
    fn new_files_past_those_listed_are_said_with_the_cap() {
        let mut listing = listing(vec![added(1)], ListedComparison::Head);
        listing.untracked = vec!["new.txt".to_owned()];
        listing.untracked_count = 3;
        listing.is_tracked_capped = true;

        let text = footer(&listing, ChangeScope::Modified, None);

        assert_eq!(
            text.omissions.as_deref(),
            Some("· 2 more new files not listed. Listing stops at 200000 tracked files.")
        );
    }

    #[test]
    fn modified_counts_a_new_file_as_changed_with_its_lines() {
        let text = footer(
            &listing(vec![added(3)], ListedComparison::Head),
            ChangeScope::Modified,
            None,
        );

        assert_eq!(text.changes, "1 changed file ·");
        assert_eq!(text.totals, Some((3, 0)));
    }

    #[test]
    fn branch_counts_its_changes_and_names_the_base_when_there_are_none() {
        let shared = ListedComparison::Branch {
            merge_base: Some("abc".to_owned()),
        };
        let with_one = footer(
            &listing(vec![added(3)], shared.clone()),
            ChangeScope::Branch,
            Some("origin/main"),
        );
        let with_none = footer(
            &listing(vec![], shared),
            ChangeScope::Branch,
            Some("origin/main"),
        );

        assert_eq!(with_one.changes, "1 changed file ·");
        assert_eq!(with_none.changes, "No changes since origin/main");
    }

    #[test]
    fn branch_with_no_base_or_no_shared_history_says_which_and_unread_says_nothing() {
        let unshared = listing(vec![], ListedComparison::Branch { merge_base: None });

        let no_base = footer(&unshared, ChangeScope::Branch, None);
        let no_history = footer(&unshared, ChangeScope::Branch, Some("origin/main"));
        let unread = footer_text(
            ListingRead::Unread,
            ChangeScope::Branch,
            Some("origin/main"),
        );
        let failed = footer_text(
            ListingRead::Failed,
            ChangeScope::Branch,
            Some("origin/main"),
        );

        assert_eq!(no_base.changes, "No base branch to compare with");
        assert_eq!(no_history.changes, "No history shared with origin/main");
        assert_eq!(unread.changes, "");
        assert_eq!(
            failed.changes,
            "Could not read the changes since origin/main"
        );
        for text in [no_base, no_history, unread, failed] {
            assert_eq!(text.omissions, None);
        }
    }
}
