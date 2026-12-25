//! The selected worktree's files as the switcher lists them: what changed, or the paths holding
//! every typed word, best first. See docs/design/quick-switcher/lists-and-matching.md.

use std::collections::{BTreeSet, HashSet};

use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::text::folded;
use multishell_git::FileListing;

use super::best_paths::BestPaths;
use super::folding::FoldedCharacters;
use super::query::SwitcherQuery;
use super::rows::{SwitcherRow, SwitcherRowKind, SwitcherTarget};
use crate::files::{can_name_a_file, file_name};

/// A word in the file's own name.
const IN_NAME: i32 = 100;
/// More for a name the word starts.
const STARTING_NAME: i32 = 50;

/// One path a search reads, folded once as the listing lands rather than on
/// every key.
struct SearchedPath {
    path: String,
    folded: String,
    is_ignored: bool,
}

/// A listing's files, ready to search.
pub(crate) struct ListedFiles {
    searched: Vec<SearchedPath>,
    /// `None` until a listing whose changes count from `HEAD` has landed.
    changed: Option<Vec<String>>,
}

impl ListedFiles {
    /// Less what is no file to open: a submodule, an ignored folder listed as
    /// one entry, and a file a sparse checkout leaves off disk.
    pub(crate) fn new(listing: &FileListing) -> ListedFiles {
        let changed = listing.changes.iter().map(|change| change.path.clone());
        ListedFiles::with_changed(listing, Some(changed.collect()))
    }

    /// Those `changed` names are searched too: a file whose deletion is staged is
    /// in no other list.
    fn with_changed(listing: &FileListing, changed: Option<Vec<String>>) -> ListedFiles {
        let submodules: HashSet<&str> = listing.submodules.iter().map(String::as_str).collect();
        let off_disk: HashSet<&str> = listing.not_checked_out.iter().map(String::as_str).collect();
        let is_file = |path: &&String| {
            !path.ends_with('/')
                && !submodules.contains(path.as_str())
                && !off_disk.contains(path.as_str())
                && can_name_a_file(path)
        };
        let searched_path = |is_ignored| {
            move |path: &String| SearchedPath {
                folded: folded(path),
                path: path.clone(),
                is_ignored,
            }
        };
        let mut searched: Vec<SearchedPath> = listing
            .tracked
            .iter()
            .chain(&listing.untracked)
            .filter(is_file)
            .map(searched_path(false))
            .chain(
                listing
                    .ignored
                    .iter()
                    .filter(is_file)
                    .map(searched_path(true)),
            )
            .collect();
        let changed = changed.map(|mut paths| {
            paths.retain(|path| is_file(&path));
            paths
        });
        let mut in_no_list: HashSet<&str> = changed.iter().flatten().map(String::as_str).collect();
        for listed in &searched {
            in_no_list.remove(listed.path.as_str());
        }
        let deleted = changed.iter().flatten();
        searched.extend(
            deleted
                .filter(|path| in_no_list.contains(path.as_str()))
                .map(searched_path(false)),
        );
        ListedFiles { searched, changed }
    }

    /// `listing`'s files, and the changes `earlier` had: its own count from the base branch.
    pub(crate) fn without_its_changes(
        listing: &FileListing,
        earlier: Option<ListedFiles>,
    ) -> ListedFiles {
        ListedFiles::with_changed(listing, earlier.and_then(|it| it.changed))
    }

    pub(crate) fn knows_changes(&self) -> bool {
        self.changed.is_some()
    }

    /// What changed, the shorter paths first, at most `limit`.
    pub(crate) fn changed_paths(&self, limit: usize) -> Vec<String> {
        let mut best = BestPaths::new(limit);
        for path in self.changed.iter().flatten() {
            best.offer(path, 0);
        }
        best.into_paths()
    }

    /// The paths holding every word, a word in the file's name counting and
    /// more at its start; only the best `limit` are kept as they go by.
    pub(crate) fn matching_paths(&self, query: &SwitcherQuery, limit: usize) -> Vec<String> {
        if query.is_empty() {
            return Vec::new();
        }
        let mut best = BestPaths::new(limit);
        for searched in &self.searched {
            if !query
                .folded_words
                .iter()
                .all(|word| searched.folded.contains(word.as_str()))
            {
                continue;
            }
            // One point under, so a tracked file wins the tie over its ignored build output.
            let score = name_score(&searched.folded, query) - i32::from(searched.is_ignored);
            best.offer(&searched.path, score);
        }
        best.into_paths()
    }
}

fn name_score(folded_path: &str, query: &SwitcherQuery) -> i32 {
    let name = file_name(folded_path);
    query
        .folded_words
        .iter()
        .filter(|word| name.contains(word.as_str()))
        .map(|word| {
            if name.starts_with(word.as_str()) {
                IN_NAME + STARTING_NAME
            } else {
                IN_NAME
            }
        })
        .sum()
}

/// The characters of `name` each word was found at, as the substring the
/// path matched by, so the bold letters are the ones that matched.
pub(crate) fn name_offsets(query: &SwitcherQuery, name: &str) -> BTreeSet<usize> {
    let folded = FoldedCharacters::new(name);
    let mut offsets = BTreeSet::new();
    for word in &query.words {
        let Some(start) = folded
            .letters
            .windows(word.len().max(1))
            .position(|window| window == word.as_slice())
        else {
            continue;
        };
        offsets.extend(
            folded.source_offsets[start..start + word.len()]
                .iter()
                .copied(),
        );
    }
    offsets
}

/// A file's row: its name, then the folder it is in.
pub(crate) fn file_row(path: &str, worktree: &WorktreeId) -> SwitcherRow {
    let (folder, name) = match path.rsplit_once('/') {
        Some((folder, name)) => (folder, name),
        None => ("", path),
    };
    SwitcherRow::new(
        SwitcherTarget::File {
            path: path.to_owned(),
            worktree: worktree.clone(),
        },
        SwitcherRowKind::File,
        name.to_owned(),
        folder.to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use multishell_git::{ChangeKind, FileChange, FileLines};

    use super::*;

    fn listing(tracked: &[&str]) -> FileListing {
        FileListing {
            tracked: tracked.iter().map(|it| (*it).to_owned()).collect(),
            ..FileListing::default()
        }
    }

    fn matching(listed: &FileListing, text: &str) -> Vec<String> {
        ListedFiles::new(listed).matching_paths(&SwitcherQuery::new(text), 10)
    }

    #[test]
    fn a_path_must_hold_every_word() {
        let listed = listing(&["src/app/main.ts", "src/lib.rs", "docs/app.md"]);
        assert_eq!(matching(&listed, "app ts"), ["src/app/main.ts"]);
    }

    #[test]
    fn a_word_in_the_files_own_name_ranks_it_above_one_in_its_folder() {
        let listed = listing(&["lib/main.rs", "src/lib.rs"]);
        assert_eq!(matching(&listed, "lib"), ["src/lib.rs", "lib/main.rs"]);
    }

    #[test]
    fn a_name_the_word_starts_ranks_above_one_it_is_inside() {
        let listed = listing(&["src/mylib.rs", "src/library.rs"]);
        assert_eq!(matching(&listed, "lib"), ["src/library.rs", "src/mylib.rs"]);
    }

    #[test]
    fn an_ignored_file_loses_the_tie_to_a_tracked_one_and_folders_and_submodules_are_left_out() {
        let listed = FileListing {
            tracked: vec!["b/app.rs".to_owned(), "vendor".to_owned()],
            submodules: vec!["vendor".to_owned()],
            ignored: vec!["a/app.rs".to_owned(), "app-cache/".to_owned()],
            ..FileListing::default()
        };
        assert_eq!(matching(&listed, "app"), ["b/app.rs", "a/app.rs"]);
        assert!(matching(&listed, "vendor").is_empty());
    }

    #[test]
    fn a_path_that_is_not_utf8_is_never_listed() {
        let listed = listing(&["src/bad\u{FFFD}.rs", "src/good.rs"]);
        assert_eq!(matching(&listed, "src"), ["src/good.rs"]);
    }

    #[test]
    fn a_file_a_sparse_checkout_left_off_disk_is_never_listed() {
        let listed = FileListing {
            not_checked_out: vec!["src/far.rs".to_owned()],
            ..listing(&["src/far.rs", "src/near.rs"])
        };
        assert_eq!(matching(&listed, "src"), ["src/near.rs"]);
    }

    fn change(path: &str, kind: ChangeKind) -> FileChange {
        FileChange {
            path: path.to_owned(),
            kind,
            lines: FileLines::NotCounted,
        }
    }

    #[test]
    fn a_file_whose_deletion_is_staged_is_found_and_one_still_tracked_only_once() {
        let listed = FileListing {
            changes: vec![
                change("src/gone.rs", ChangeKind::Deleted),
                change("src/kept.rs", ChangeKind::Modified),
            ],
            ..listing(&["src/kept.rs"])
        };
        assert_eq!(matching(&listed, "src"), ["src/gone.rs", "src/kept.rs"]);
    }

    #[test]
    fn a_listing_counted_from_the_base_finds_the_deletions_known_since_head_and_not_its_own() {
        let since_head = FileListing {
            changes: vec![change("staged.rs", ChangeKind::Deleted)],
            ..listing(&["kept.rs"])
        };
        let since_base = FileListing {
            changes: vec![change("committed.rs", ChangeKind::Deleted)],
            ..listing(&["kept.rs"])
        };
        let found = |earlier| {
            ListedFiles::without_its_changes(&since_base, earlier)
                .matching_paths(&SwitcherQuery::new("rs"), 10)
        };
        assert_eq!(found(None), ["kept.rs"]);
        assert_eq!(
            found(Some(ListedFiles::new(&since_head))),
            ["kept.rs", "staged.rs"]
        );
    }

    #[test]
    fn what_changed_lists_files_shortest_path_first_without_folders() {
        let listed = FileListing {
            changes: ["src/deep/b.rs", "a.rs", "new/"]
                .map(|path| change(path, ChangeKind::Modified))
                .into(),
            ..FileListing::default()
        };
        assert_eq!(
            ListedFiles::new(&listed).changed_paths(10),
            ["a.rs", "src/deep/b.rs"]
        );
    }

    #[test]
    fn the_bold_letters_of_a_files_name_are_the_words_found_in_it() {
        let query = SwitcherQuery::new("app ts");
        assert_eq!(
            name_offsets(&query, "Shortcuts.swift"),
            BTreeSet::from([7, 8])
        );
    }

    #[test]
    fn a_file_at_the_top_has_no_folder() {
        let row = file_row("README.md", &WorktreeId::new("/w"));
        assert_eq!(
            (row.title.as_str(), row.location.as_str()),
            ("README.md", "")
        );
        let row = file_row("src/lib.rs", &WorktreeId::new("/w"));
        assert_eq!(
            (row.title.as_str(), row.location.as_str()),
            ("lib.rs", "src")
        );
    }
}
