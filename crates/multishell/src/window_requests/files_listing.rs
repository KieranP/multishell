//! What `multishell files list` and `files search` print.

use multishell_core::model::settings::ChangeScope;
use multishell_core::shared::command_word::CommandWord;
use multishell_daemon::control::WorktreeControlId;
use multishell_git::{ChangeKind, TextSearchFileHits, TextSearchQuery};
use serde_json::{Value, json};

use crate::files_panel::{FileTreeRow, PanelPage, SearchAnswer};
use crate::json_record::without_missing;

/// What a listing is of, besides its rows.
pub(super) struct ListedPage<'a> {
    pub(super) worktree: WorktreeControlId,
    pub(super) page: PanelPage,
    pub(super) scope: ChangeScope,
    pub(super) filter: &'a str,
    pub(super) is_reading: bool,
    /// The file whose tab is in front, or at the top of the All changes tab
    /// in front, its row lit.
    pub(super) shown_file: Option<&'a str>,
}

pub(super) fn files_listing(listed: ListedPage<'_>, rows: &[FileTreeRow]) -> Value {
    let rows: Vec<Value> = rows
        .iter()
        .map(|row| row_listing(row, row.is_shown(listed.shown_file)))
        .collect();
    let change_scope = (listed.page == PanelPage::Changes).then_some(listed.scope);
    without_missing(json!({
        "worktree": listed.worktree,
        "page": listed.page.mode().word(),
        "filterText": listed.filter,
        "isReading": listed.is_reading,
        "rows": rows,
        "changeScope": change_scope,
    }))
}

fn row_listing(row: &FileTreeRow, is_shown: bool) -> Value {
    without_missing(json!({
        "path": row.path,
        "name": row.name,
        "parentFolder": row.parent_folder,
        "depth": row.depth,
        "isFolder": row.is_folder,
        "isExpanded": row.is_expanded,
        "change": row.change.map(change_word),
        "insertions": row.lines.map(|lines| lines.insertions),
        "deletions": row.lines.map(|lines| lines.deletions),
        "isIgnored": row.is_ignored,
        "isShown": is_shown,
    }))
}

fn change_word(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Added => "added",
        ChangeKind::Deleted => "deleted",
        ChangeKind::Modified => "modified",
    }
}

/// A search git cut short lists what it found before, beside the failure.
pub(super) fn search_listing(
    worktree: WorktreeControlId,
    query: &TextSearchQuery,
    answer: &SearchAnswer,
) -> Value {
    let results = &answer.results;
    let files: Vec<Value> = results.files.iter().map(file_listing).collect();
    without_missing(json!({
        "worktree": worktree,
        "query": query,
        "matchCount": results.match_count,
        "isCapped": results.is_capped,
        "files": files,
        "failure": answer.failure.as_ref().map(|failure| failure.text()),
    }))
}

fn file_listing(file: &TextSearchFileHits) -> Value {
    let lines: Vec<Value> = file
        .hits
        .iter()
        .map(|hit| {
            json!({
                "line": hit.line,
                "text": hit.text,
                "isCut": hit.is_cut_at_start || hit.is_cut_at_end,
                "matchCount": hit.match_count,
            })
        })
        .collect();
    json!({
        "path": file.path,
        "matchCount": file.match_count(),
        "lines": lines,
    })
}

#[cfg(test)]
mod tests {
    use multishell_git::TextSearchResults;

    use super::*;
    use crate::files_panel::SearchFailure;
    use crate::git_state::line_counts::LineCounts;

    fn row(path: &str, change: Option<ChangeKind>, lines: Option<LineCounts>) -> FileTreeRow {
        FileTreeRow {
            change,
            lines,
            ..FileTreeRow::of_file_for_test(path)
        }
    }

    fn listed(page: PanelPage) -> ListedPage<'static> {
        ListedPage {
            worktree: "worktree:/w".into(),
            page,
            scope: ChangeScope::Branch,
            filter: "",
            is_reading: false,
            shown_file: Some("b.rs"),
        }
    }

    #[test]
    fn a_changes_listing_names_its_scope_and_leaves_out_what_a_row_lacks() {
        let rows = [
            row(
                "a.rs",
                Some(ChangeKind::Modified),
                Some(LineCounts::new(2, 1)),
            ),
            row("b.rs", None, None),
        ];
        let listing = files_listing(listed(PanelPage::Changes), &rows);
        assert_eq!(listing["page"], "git");
        assert_eq!(listing["changeScope"], "branch");
        assert_eq!(listing["rows"][0]["change"], "modified");
        assert_eq!(listing["rows"][0]["insertions"], 2);
        assert!(listing["rows"][1].get("change").is_none());
        assert!(listing["rows"][1].get("parentFolder").is_none());
    }

    #[test]
    fn only_the_file_whose_tab_is_in_front_is_listed_as_shown() {
        let rows = [row("a.rs", None, None), row("b.rs", None, None)];
        let listing = files_listing(listed(PanelPage::Files), &rows);
        assert_eq!(listing["rows"][0]["isShown"], false);
        assert_eq!(listing["rows"][1]["isShown"], true);
    }

    #[test]
    fn a_files_listing_has_no_change_scope() {
        let listing = files_listing(listed(PanelPage::Files), &[]);
        assert_eq!(listing["page"], "files");
        assert!(listing.get("changeScope").is_none());
    }

    #[test]
    fn a_failed_search_lists_its_failure_beside_what_it_found_before() {
        let query = TextSearchQuery {
            text: "x".to_owned(),
            ..TextSearchQuery::default()
        };
        let listing = |failure| {
            let mut results = TextSearchResults::default();
            results.add_files(vec![TextSearchFileHits {
                path: "a.txt".to_owned(),
                hits: Vec::new(),
            }]);
            let answer = SearchAnswer { results, failure };
            search_listing("worktree:/w".into(), &query, &answer)
        };

        let failed = listing(Some(SearchFailure::Said("bad regex".to_owned())));
        assert_eq!(failed["failure"], "bad regex");
        assert_eq!(failed["query"]["text"], "x");
        assert_eq!(failed["files"][0]["path"], "a.txt");
        assert!(listing(None).get("failure").is_none());
    }
}
