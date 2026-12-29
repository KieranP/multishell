//! What the Files panel's footer says of the changes listed and of what it
//! left out. See docs/design/files/panel.md.

use multishell_core::model::settings::ChangeScope;
use multishell_git::{FileListing, ListedComparison, TRACKED_PATH_LIMIT};

use super::file_tree::FileTreeChanges;
use crate::git_state::line_counts::{LineCounts, line_count_words};
use crate::words::t;

/// The words, then the line totals drawn coloured after them, then the rest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct FooterText {
    pub(super) changes: String,
    pub(super) totals: Option<LineCounts>,
    /// No history shared with the base, and what the list left out, a dot before each.
    pub(super) after_totals: Option<String>,
}

impl FooterText {
    /// All of it as one line, for a footer too narrow to show it.
    pub(super) fn whole(&self) -> String {
        let totals = self.totals.map(|totals| {
            let (inserted, deleted) = line_count_words(totals);
            format!("{inserted} {deleted}")
        });
        let changes = Some(self.changes.clone()).filter(|it| !it.is_empty());
        let parts = [changes, totals, self.after_totals.clone()];
        parts.into_iter().flatten().collect::<Vec<_>>().join(" ")
    }
}

/// Where the listing read stands.
pub(super) enum ListingRead<'a> {
    Unread,
    /// Under Branch in a project with no base branch, so nothing is read.
    NoBase,
    /// It could not be read, and no earlier one is left to show.
    Failed,
    Read(&'a FileListing, &'a FileTreeChanges),
}

/// `base` is the base branch's short name, which only Branch says. The cap on tracked files
/// is the last listing's, said too where no changes are listed.
pub(super) fn footer_text(
    read: ListingRead<'_>,
    is_tracked_capped: bool,
    scope: ChangeScope,
    base: &str,
) -> FooterText {
    let on_branch = scope == ChangeScope::Branch;
    let parted = |omissions: String| t!("files-panel-left-out", omissions = omissions);
    let cap = omissions(0, is_tracked_capped);
    let cap_alone = || FooterText {
        after_totals: cap.clone(),
        ..FooterText::default()
    };
    let said = |changes: String| FooterText {
        changes,
        totals: None,
        after_totals: cap.clone().map(parted),
    };
    let base = base.to_owned();
    let (listing, changes) = match read {
        ListingRead::Unread => return cap_alone(),
        ListingRead::NoBase => return said(t!("files-panel-no-base-branch")),
        ListingRead::Failed if on_branch => {
            return said(t!("files-panel-changes-unreadable", base = base));
        }
        ListingRead::Failed => return cap_alone(),
        ListingRead::Read(listing, changes) => (listing, changes),
    };
    let shares_no_history =
        on_branch && listing.comparison == Some(ListedComparison::Branch { merge_base: None });
    let count = changes.count();
    let text = match (count, on_branch) {
        (0, false) => t!("files-panel-no-changed-files"),
        (0, true) if shares_no_history => t!("files-panel-no-changes-since", base = "HEAD"),
        (0, true) => t!("files-panel-no-changes-since", base = base.clone()),
        _ if shares_no_history => t!("files-panel-changed-files-since-head", count = count),
        _ => t!("files-panel-changed-files", count = count),
    };
    let no_history = shares_no_history.then(|| t!("files-panel-no-shared-history", base = base));
    let unlisted = listing
        .untracked_count
        .saturating_sub(listing.untracked.len());
    let notes = no_history
        .into_iter()
        .chain(omissions(unlisted, is_tracked_capped))
        .map(parted)
        .collect::<Vec<_>>();
    FooterText {
        after_totals: (!notes.is_empty()).then(|| notes.join(" ")),
        changes: text,
        totals: (count > 0).then(|| changes.line_totals()),
    }
}

/// The new files past those listed, and the tracked files past the cap.
fn omissions(unlisted: usize, is_tracked_capped: bool) -> Option<String> {
    let mut parts = Vec::new();
    if unlisted > 0 {
        parts.push(t!("files-panel-more-new-files", count = unlisted));
    }
    if is_tracked_capped {
        parts.push(t!("files-panel-tracked-cap", count = TRACKED_PATH_LIMIT));
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

#[cfg(test)]
mod tests {
    use multishell_git::{ChangeKind, FileChange, FileLines};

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

    fn footer(listing: &FileListing, scope: ChangeScope, base: &str) -> FooterText {
        let changes = FileTreeChanges::new(&listing.changes);
        let read = ListingRead::Read(listing, &changes);
        footer_text(read, listing.is_tracked_capped, scope, base)
    }

    #[test]
    fn the_cap_is_said_where_branch_lists_no_changes() {
        let unlisted = |read| footer_text(read, true, ChangeScope::Branch, "origin/main");

        let texts = [unlisted(ListingRead::NoBase), unlisted(ListingRead::Failed)];

        for text in texts {
            assert_eq!(
                text.after_totals.as_deref(),
                Some("· Listing stops at 200000 tracked files."),
                "{}",
                text.changes
            );
        }
    }

    #[test]
    fn the_cap_stands_alone_before_the_changes_are_read() {
        let text = footer_text(
            ListingRead::Unread,
            true,
            ChangeScope::Branch,
            "origin/main",
        );

        assert_eq!(text.changes, "");
        assert_eq!(text.whole(), "Listing stops at 200000 tracked files.");
    }

    #[test]
    fn what_the_panel_left_out_is_parted_from_the_changes_with_a_dot() {
        let mut capped = listing(vec![], ListedComparison::Head);
        capped.is_tracked_capped = true;

        let text = footer(&capped, ChangeScope::Modified, "");

        assert_eq!(text.changes, "No changed files");
        assert_eq!(
            text.after_totals.as_deref(),
            Some("· Listing stops at 200000 tracked files.")
        );
    }

    #[test]
    fn the_whole_text_runs_the_changes_their_totals_and_what_was_left_out_together() {
        let mut capped = listing(vec![added(3)], ListedComparison::Head);
        capped.is_tracked_capped = true;

        let text = footer(&capped, ChangeScope::Modified, "");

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

        let text = footer(&listing, ChangeScope::Modified, "");

        assert_eq!(
            text.after_totals.as_deref(),
            Some("· 2 more new files not listed. Listing stops at 200000 tracked files.")
        );
    }

    #[test]
    fn modified_counts_a_new_file_as_changed_with_its_lines() {
        let text = footer(
            &listing(vec![added(3)], ListedComparison::Head),
            ChangeScope::Modified,
            "",
        );

        assert_eq!(text.changes, "1 changed file ·");
        assert_eq!(text.totals, Some(LineCounts::new(3, 0)));
    }

    #[test]
    fn branch_counts_its_changes_and_names_the_base_when_there_are_none() {
        let shared = ListedComparison::Branch {
            merge_base: Some("abc".to_owned()),
        };
        let with_one = footer(
            &listing(vec![added(3)], shared.clone()),
            ChangeScope::Branch,
            "origin/main",
        );
        let with_none = footer(&listing(vec![], shared), ChangeScope::Branch, "origin/main");

        assert_eq!(with_one.changes, "1 changed file ·");
        assert_eq!(with_none.changes, "No changes since origin/main");
    }

    #[test]
    fn branch_with_no_shared_history_counts_its_files_from_head_and_says_why() {
        let unshared = ListedComparison::Branch { merge_base: None };
        let mut with_one = listing(vec![added(3)], unshared.clone());
        with_one.untracked = vec!["new.txt".to_owned()];
        with_one.untracked_count = 3;
        let texts = [with_one, listing(vec![], unshared)]
            .map(|listing| footer(&listing, ChangeScope::Branch, "origin/main").whole());

        assert_eq!(
            texts,
            [
                "1 changed file since HEAD · +3 \u{2212}0 · No history shared with origin/main \
                 · 2 more new files not listed.",
                "No changes since HEAD · No history shared with origin/main",
            ]
        );
    }

    #[test]
    fn branch_with_no_base_says_so_and_unread_says_nothing() {
        let no_base = footer_text(ListingRead::NoBase, false, ChangeScope::Branch, "");
        let unread = footer_text(
            ListingRead::Unread,
            false,
            ChangeScope::Branch,
            "origin/main",
        );
        let failed = footer_text(
            ListingRead::Failed,
            false,
            ChangeScope::Branch,
            "origin/main",
        );

        assert_eq!(no_base.changes, "No base branch to compare with");
        assert_eq!(unread.changes, "");
        assert_eq!(
            failed.changes,
            "Could not read the changes since origin/main"
        );
        for text in [no_base, unread, failed] {
            assert_eq!(text.after_totals, None);
        }
    }
}
