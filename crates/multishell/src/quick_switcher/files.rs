//! The selected worktree's files as the switcher read them, once an
//! opening, and the last search over them.

use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::FileListing;

use super::file_matches::ListedFiles;
use super::query::SwitcherQuery;
use super::sections::FILES_KEPT;

pub(crate) struct SwitcherFiles {
    worktree: WorktreeId,
    /// `None` while the read is under way, or after it failed.
    listed: Option<ListedFiles>,
    is_reading: bool,
    /// The last search and the paths it kept, so a redraw with the same text,
    /// or Tab between All and Files, does not search every path again.
    last_search: Option<(SwitcherQuery, Vec<String>)>,
}

impl SwitcherFiles {
    /// A read of `worktree`'s files, under way.
    pub(crate) fn reading(worktree: WorktreeId) -> SwitcherFiles {
        SwitcherFiles {
            worktree,
            listed: None,
            is_reading: true,
            last_search: None,
        }
    }

    pub(crate) fn worktree(&self) -> &WorktreeId {
        &self.worktree
    }

    pub(crate) fn is_reading(&self) -> bool {
        self.is_reading
    }

    /// A read that failed lists nothing, and is not asked again until the
    /// switcher opens again, as it would fail on every key.
    pub(crate) fn land(&mut self, listing: Option<&FileListing>) {
        self.is_reading = false;
        self.listed = listing.map(ListedFiles::new);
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
        let mut files = SwitcherFiles::reading(WorktreeId::from("/w"));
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
        let mut files = SwitcherFiles::reading(WorktreeId::from("/w"));
        files.land(None);
        assert!(!files.is_reading());
        assert!(files.paths(&SwitcherQuery::new(""), 5).is_empty());
    }
}
