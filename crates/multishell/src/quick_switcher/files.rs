//! The selected worktree's files as the switcher read them, once an opening
//! and again as Show Hidden Files turns, and the last search over them.

use multishell_core::model::worktree::WorktreeId;
use multishell_git::FileListing;

use super::file_matches::ListedFiles;
use super::query::SwitcherQuery;
use super::sections::FILES_KEPT;

pub(crate) struct SwitcherFiles {
    worktree: WorktreeId,
    /// `None` while the first read is under way, or after it failed.
    listed: Option<ListedFiles>,
    is_reading: bool,
    /// Whether the last read asked for what git ignores.
    lists_ignored: bool,
    /// The last search and the paths it kept, so a redraw with the same text,
    /// or Tab between All and Files, does not search every path again.
    last_search: Option<(SwitcherQuery, Vec<String>)>,
}

impl SwitcherFiles {
    /// A read of `worktree`'s files, under way.
    pub(crate) fn reading(worktree: WorktreeId, lists_ignored: bool) -> SwitcherFiles {
        SwitcherFiles {
            worktree,
            listed: None,
            is_reading: true,
            lists_ignored,
            last_search: None,
        }
    }

    /// Another read under way, what the last one listed kept until it lands.
    pub(crate) fn reading_again(self, lists_ignored: bool) -> SwitcherFiles {
        SwitcherFiles {
            is_reading: true,
            lists_ignored,
            ..self
        }
    }

    /// Whether the last read asked for these files, landed or not.
    pub(crate) fn answers(&self, worktree: &WorktreeId, lists_ignored: bool) -> bool {
        self.worktree == *worktree && self.lists_ignored == lists_ignored
    }

    pub(crate) fn worktree(&self) -> &WorktreeId {
        &self.worktree
    }

    pub(crate) fn is_reading(&self) -> bool {
        self.is_reading
    }

    /// Nothing is held yet to answer `query` from, and may be once the read lands.
    pub(crate) fn is_first_read(&self, query: &SwitcherQuery) -> bool {
        let can_answer = |it: &ListedFiles| !query.is_empty() || it.knows_changes();
        self.is_reading && !self.listed.as_ref().is_some_and(can_answer)
    }

    /// A read that failed leaves what was listed, and is not asked again until
    /// the switcher opens again, as it would fail on every key.
    pub(crate) fn land(&mut self, listing: Option<&FileListing>) {
        self.is_reading = false;
        if let Some(listing) = listing {
            self.listed = Some(ListedFiles::new(listing));
            self.last_search = None;
        }
    }

    /// Files to search until the read under way lands, from a listing whose changes count from
    /// the base branch, where the switcher lists those since `HEAD`.
    pub(crate) fn search_meanwhile(&mut self, listing: &FileListing) {
        let earlier = self.listed.take();
        self.listed = Some(ListedFiles::without_its_changes(listing, earlier));
        self.last_search = None;
    }

    /// Searches for `query` where the last search was for other text.
    pub(crate) fn search(&mut self, query: &SwitcherQuery) {
        let Some(listed) = &self.listed else {
            return;
        };
        if query.is_empty()
            || self
                .last_search
                .as_ref()
                .is_some_and(|(searched, _)| searched == query)
        {
            return;
        }
        let paths = listed.matching_paths(query, FILES_KEPT);
        self.last_search = Some((query.clone(), paths));
    }

    /// What changed with no text, else the paths the text names, best first.
    pub(crate) fn paths(&self, query: &SwitcherQuery, limit: usize) -> Vec<String> {
        let Some(listed) = &self.listed else {
            return Vec::new();
        };
        if query.is_empty() {
            return listed.changed_paths(limit);
        }
        match &self.last_search {
            Some((searched, paths)) if searched == query => {
                paths.iter().take(limit).cloned().collect()
            }
            _ => listed.matching_paths(query, limit),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_under_way_lists_nothing_and_one_landed_lists_its_files() {
        let mut files = SwitcherFiles::reading(WorktreeId::new("/w"), false);
        let query = SwitcherQuery::new("lib");
        assert!(files.is_reading());
        assert!(files.paths(&query, 5).is_empty());
        let listing = FileListing {
            tracked: vec!["src/lib.rs".to_owned(), "src/main.rs".to_owned()],
            ..FileListing::default()
        };
        files.land(Some(&listing));
        files.search(&query);
        assert!(!files.is_reading());
        assert_eq!(files.paths(&query, 5), ["src/lib.rs"]);
    }

    #[test]
    fn a_failed_read_lists_nothing_and_reads_no_more() {
        let mut files = SwitcherFiles::reading(WorktreeId::new("/w"), false);
        files.land(None);
        assert!(!files.is_reading());
        assert!(files.paths(&SwitcherQuery::new(""), 5).is_empty());
    }

    #[test]
    fn a_read_made_again_keeps_what_was_listed_until_it_lands_and_where_it_fails() {
        let worktree = WorktreeId::new("/w");
        let listing = FileListing {
            tracked: vec!["src/lib.rs".to_owned()],
            ..FileListing::default()
        };
        let query = SwitcherQuery::new("lib");
        let mut files = SwitcherFiles::reading(worktree.clone(), false);
        files.land(Some(&listing));

        let mut files = files.reading_again(true);
        assert!(files.answers(&worktree, true) && !files.answers(&worktree, false));
        assert!(files.is_reading() && !files.is_first_read(&query));
        assert_eq!(files.paths(&query, 5), ["src/lib.rs"]);

        files.land(None);
        assert!(!files.is_reading());
        assert_eq!(files.paths(&query, 5), ["src/lib.rs"]);
    }
}
