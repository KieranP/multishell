//! What `multishell files list` and `files search` print, as the Swift
//! helper's FilesListing and TextSearchListing wrote them.

use multishell_core::model::settings::ChangeScope;
use multishell_daemon::{ChangeKind, TextSearchQuery};
use serde_json::{Map, Value, json};

use super::file_tree::FileTreeRow;
use super::pane_toggle::PanelPage;
use super::worktree_panel::SearchAnswer;

/// What a listing is of, besides its rows.
pub(crate) struct ListedPage<'a> {
    /// The worktree's control id.
    pub(crate) worktree: String,
    pub(crate) page: PanelPage,
    pub(crate) scope: ChangeScope,
    pub(crate) filter: &'a str,
    pub(crate) is_reading: bool,
    /// The file whose tab is in front, or at the top of the All changes tab
    /// in front, its row lit.
    pub(crate) shown_file: Option<&'a str>,
}

pub(crate) fn files_listing(listed: ListedPage<'_>, rows: &[FileTreeRow]) -> Value {
    let rows: Vec<Value> = rows
        .iter()
        .map(|row| row_listing(row, row.is_shown(listed.shown_file)))
        .collect();
    let mut listing = json!({
        "worktree": listed.worktree,
        "page": listed.page.mode().command_name(),
        "filterText": listed.filter,
        "isReading": listed.is_reading,
        "rows": rows,
    });
    if listed.page == PanelPage::Changes
        && let (Some(object), Ok(scope)) =
            (listing.as_object_mut(), serde_json::to_value(listed.scope))
    {
        object.insert("changeScope".to_owned(), scope);
    }
    listing
}

fn row_listing(row: &FileTreeRow, is_shown: bool) -> Value {
    let mut listed = Map::new();
    listed.insert("path".to_owned(), json!(row.path));
    listed.insert("name".to_owned(), json!(row.name));
    if let Some(folder) = &row.parent_folder {
        listed.insert("parentFolder".to_owned(), json!(folder));
    }
    listed.insert("depth".to_owned(), json!(row.depth));
    listed.insert("isFolder".to_owned(), json!(row.is_folder));
    listed.insert("isExpanded".to_owned(), json!(row.is_expanded));
    if let Some(kind) = row.change {
        listed.insert("change".to_owned(), json!(change_name(kind)));
    }
    if let Some((insertions, deletions)) = row.lines {
        listed.insert("insertions".to_owned(), json!(insertions));
        listed.insert("deletions".to_owned(), json!(deletions));
    }
    listed.insert("isIgnored".to_owned(), json!(row.is_ignored));
    listed.insert("isShown".to_owned(), json!(is_shown));
    Value::Object(listed)
}

fn change_name(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Added => "added",
        ChangeKind::Deleted => "deleted",
        ChangeKind::Modified => "modified",
    }
}

/// A failure lists no files, as git's refusal leaves none.
pub(crate) fn search_listing(
    worktree: String,
    query: &TextSearchQuery,
    answer: &SearchAnswer,
) -> Value {
    let mut listing = json!({
        "worktree": worktree,
        "query": query,
        "matchCount": 0,
        "isCapped": false,
        "files": [],
    });
    let Some(object) = listing.as_object_mut() else {
        return listing;
    };
    match answer {
        Ok(results) => {
            let files: Vec<Value> = results
                .files
                .iter()
                .map(|file| {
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
                })
                .collect();
            object.insert("matchCount".to_owned(), json!(results.match_count));
            object.insert("isCapped".to_owned(), json!(results.is_capped));
            object.insert("files".to_owned(), json!(files));
        }
        Err(failure) => {
            object.insert("failure".to_owned(), json!(failure.text()));
        }
    }
    listing
}

#[cfg(test)]
mod tests {
    use multishell_daemon::TextSearchResults;

    use super::super::worktree_panel::SearchFailure;
    use super::*;

    fn row(path: &str, change: Option<ChangeKind>, lines: Option<(usize, usize)>) -> FileTreeRow {
        FileTreeRow {
            path: path.to_owned(),
            name: path.to_owned(),
            parent_folder: None,
            depth: 0,
            is_folder: false,
            is_expanded: false,
            is_repository: false,
            change,
            lines,
            shows_change_dot: false,
            is_ignored: false,
            is_openable: true,
        }
    }

    fn listed(page: PanelPage) -> ListedPage<'static> {
        ListedPage {
            worktree: "worktree:/w".to_owned(),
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
            row("a.rs", Some(ChangeKind::Modified), Some((2, 1))),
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
    fn a_failed_search_lists_its_failure_and_no_files() {
        let query = TextSearchQuery {
            text: "x".to_owned(),
            ..TextSearchQuery::default()
        };
        let failed = search_listing(
            "worktree:/w".to_owned(),
            &query,
            &Err(SearchFailure::Said("bad regex".to_owned())),
        );
        assert_eq!(failed["failure"], "bad regex");
        assert_eq!(failed["query"]["text"], "x");
        let found = search_listing(
            "worktree:/w".to_owned(),
            &query,
            &Ok(TextSearchResults::default()),
        );
        assert!(found.get("failure").is_none());
        assert_eq!(found["matchCount"], 0);
    }
}
