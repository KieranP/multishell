use std::collections::{HashMap, HashSet};

use multishell_git::{ChangeKind, FileChange, FileLines, FileListing, FolderContents, FolderEntry};

use super::*;

fn strings(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|it| (*it).to_owned()).collect()
}

fn change(path: &str, kind: ChangeKind, insertions: usize, deletions: usize) -> FileChange {
    FileChange {
        path: path.to_owned(),
        kind,
        lines: FileLines::Counted {
            insertions,
            deletions,
        },
    }
}

fn fixture() -> FileListing {
    FileListing {
        tracked: strings(&[
            "README.md",
            "Sources/App/View.swift",
            "Sources/App/main.swift",
            "Tests/AppTests/Detail/A.swift",
            "vendor",
        ]),
        submodules: strings(&["vendor"]),
        untracked: strings(&["new.txt"]),
        untracked_count: 1,
        changes: vec![
            change("Tests/AppTests/Detail/A.swift", ChangeKind::Modified, 4, 1),
            change("new.txt", ChangeKind::Added, 2, 0),
        ],
        ..FileListing::default()
    }
}

struct Panel {
    listing: FileListing,
    page: FilesPage,
    expanded: HashSet<String>,
    collapsed: HashSet<String>,
    filter: String,
    read_ignored_folders: HashMap<String, Arc<FolderContents>>,
    read_repositories: HashMap<String, Arc<FileListing>>,
}

impl Panel {
    fn new(listing: FileListing, page: FilesPage) -> Panel {
        Panel {
            listing,
            page,
            expanded: HashSet::new(),
            collapsed: HashSet::new(),
            filter: String::new(),
            read_ignored_folders: HashMap::new(),
            read_repositories: HashMap::new(),
        }
    }

    fn rows(&self) -> Vec<FileTreeRow> {
        let changes = FileTreeChanges::new(&self.listing.changes);
        let tree = FileTree::of(&ListedPaths {
            page: self.page,
            listing: Arc::new(self.listing.clone()),
            read_ignored_folders: self.read_ignored_folders.clone(),
            read_repositories: self.read_repositories.clone(),
        });
        tree.rows(&TreeInputs {
            ignored_roots: &IgnoredRoots::of(&self.listing),
            changes: &changes,
            expanded: &self.expanded,
            collapsed: &self.collapsed,
            filter: &self.filter,
            read_repositories: &self.read_repositories,
        })
    }

    fn names(&self) -> Vec<String> {
        self.rows().into_iter().map(|row| row.name).collect()
    }
}

#[test]
fn the_files_page_lists_folders_first_and_shut_with_a_dot_where_they_hold_a_change() {
    let rows = Panel::new(fixture(), FilesPage::Files).rows();

    let names: Vec<&str> = rows.iter().map(|it| it.name.as_str()).collect();
    assert_eq!(
        names,
        ["Sources", "Tests", "vendor", "new.txt", "README.md"]
    );
    let dots: Vec<bool> = rows.iter().map(|it| it.shows_change_dot).collect();
    assert_eq!(dots, [false, true, false, false, false]);
    assert!(rows[2].is_repository && rows[2].is_folder);
    assert_eq!(rows[3].lines, Some(LineCounts::new(2, 0)));
    assert_eq!(rows[3].change, Some(ChangeKind::Added));
}

#[test]
fn an_opened_folder_shows_its_contents_one_level_in() {
    let mut panel = Panel::new(fixture(), FilesPage::Files);
    panel.expanded = HashSet::from(["Sources".to_owned(), "Sources/App".to_owned()]);

    let rows = panel.rows();

    let first: Vec<(&str, usize)> = rows[..4]
        .iter()
        .map(|it| (it.name.as_str(), it.depth))
        .collect();
    assert_eq!(
        first,
        [
            ("Sources", 0),
            ("App", 1),
            ("main.swift", 2),
            ("View.swift", 2)
        ]
    );
}

#[test]
fn an_opened_folder_holding_a_change_shows_no_dot() {
    let mut panel = Panel::new(fixture(), FilesPage::Files);
    panel.expanded = HashSet::from(["Tests".to_owned()]);

    let rows = panel.rows();

    assert!(
        !rows
            .iter()
            .any(|row| row.shows_change_dot && row.path == "Tests")
    );
    assert!(
        rows.iter()
            .any(|row| row.path == "Tests/AppTests" && row.shows_change_dot)
    );
}

#[test]
fn the_changes_page_shows_only_changes_with_each_chain_of_single_child_folders_merged() {
    let mut panel = Panel::new(fixture(), FilesPage::Changes);

    assert_eq!(
        panel.names(),
        ["Tests/AppTests/Detail", "A.swift", "new.txt"]
    );
    let merged = &panel.rows()[0];
    assert_eq!(merged.path, "Tests/AppTests/Detail");

    panel.collapsed = HashSet::from(["Tests/AppTests/Detail".to_owned()]);
    assert_eq!(panel.names(), ["Tests/AppTests/Detail", "new.txt"]);
}

#[test]
fn siblings_sort_as_finder_does_case_aside_and_numbers_by_value() {
    let listing = FileListing {
        tracked: strings(&["b10.txt", "B2.txt", "a.txt", "README.md", "new.txt"]),
        ..FileListing::default()
    };

    assert_eq!(
        Panel::new(listing, FilesPage::Files).names(),
        ["a.txt", "B2.txt", "b10.txt", "new.txt", "README.md"]
    );
}

#[test]
fn a_filter_lists_every_matching_file_flat_with_its_folder() {
    let mut panel = Panel::new(fixture(), FilesPage::Files);
    panel.filter = "VIEW".to_owned();

    let rows = panel.rows();

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "View.swift");
    assert_eq!(rows[0].parent_folder.as_deref(), Some("Sources/App"));
    assert_eq!(rows[0].depth, 0);
}

#[test]
fn a_filtered_file_whose_name_starts_with_a_combining_mark_keeps_the_mark() {
    let listing = FileListing {
        tracked: strings(&["docs/\u{301}e.txt"]),
        ..FileListing::default()
    };
    let mut panel = Panel::new(listing, FilesPage::Files);
    panel.filter = "txt".to_owned();

    let rows = panel.rows();

    assert_eq!(rows[0].name, "\u{301}e.txt");
    assert_eq!(rows[0].parent_folder.as_deref(), Some("docs"));
}

#[test]
fn a_filter_lists_a_submodule_or_nested_repository_as_a_repository_by_name() {
    let mut listing = fixture();
    listing.untracked.push("nested/".to_owned());
    listing.changes = vec![
        change("vendor", ChangeKind::Modified, 1, 0),
        change("nested/", ChangeKind::Added, 0, 0),
    ];
    for page in [FilesPage::Files, FilesPage::Changes] {
        let mut panel = Panel::new(listing.clone(), page);
        panel.filter = "e".to_owned();

        let repositories: Vec<(String, bool)> = panel
            .rows()
            .into_iter()
            .filter(|it| it.is_folder)
            .map(|it| (it.name, it.is_repository))
            .collect();
        assert_eq!(
            repositories,
            [("nested".to_owned(), true), ("vendor".to_owned(), true)],
            "{page:?}"
        );
    }
}

#[test]
fn a_filtered_row_says_all_a_tree_row_does_and_a_shut_repository_shows_no_dot() {
    let mut panel = Panel::new(fixture(), FilesPage::Files);
    panel
        .listing
        .changes
        .push(change("vendor/lib.c", ChangeKind::Modified, 3, 1));
    panel
        .listing
        .changes
        .push(change("vendor", ChangeKind::Modified, 1, 0));
    panel.filter = "vendor".to_owned();
    let vendor = |is_expanded| FileTreeRow {
        is_folder: true,
        is_repository: true,
        is_expanded,
        change: Some(ChangeKind::Modified),
        lines: Some(LineCounts::new(1, 0)),
        ..FileTreeRow::of_file_for_test("vendor")
    };

    let shut = panel.rows();
    panel.expanded = HashSet::from(["vendor".to_owned()]);
    let open = panel.rows();
    panel.filter = "a.swift".to_owned();
    let file = panel.rows();

    assert_eq!(shut[0], vendor(false));
    assert_eq!(open[0], vendor(true));
    assert_eq!(
        file,
        [FileTreeRow {
            path: "Tests/AppTests/Detail/A.swift".to_owned(),
            parent_folder: Some("Tests/AppTests/Detail".to_owned()),
            change: Some(ChangeKind::Modified),
            lines: Some(LineCounts::new(4, 1)),
            ..FileTreeRow::of_file_for_test("A.swift")
        }]
    );
}

#[test]
fn a_nested_repository_opened_then_shut_still_matches_a_filter_on_the_changes_page() {
    let listing = FileListing {
        untracked: strings(&["nested/"]),
        changes: vec![change("nested/", ChangeKind::Added, 0, 0)],
        ..FileListing::default()
    };
    let mut panel = Panel::new(listing, FilesPage::Changes);
    panel.read_repositories = HashMap::from([("nested".to_owned(), Arc::default())]);
    panel.filter = "nest".to_owned();

    assert_eq!(panel.names(), ["nested"]);
}

#[test]
fn a_file_replaced_by_a_folder_of_its_name_keeps_a_row_beside_the_folder() {
    let listing = FileListing {
        changes: vec![
            change("docs", ChangeKind::Deleted, 0, 1),
            change("docs/x.md", ChangeKind::Added, 1, 0),
        ],
        ..FileListing::default()
    };
    for page in [FilesPage::Files, FilesPage::Changes] {
        let rows = Panel::new(listing.clone(), page).rows();

        let docs: Vec<&FileTreeRow> = rows.iter().filter(|it| it.path == "docs").collect();
        assert_eq!(docs.len(), 2, "{page:?}");
        let file = docs.iter().find(|it| !it.is_folder).unwrap();
        let folder = docs.iter().find(|it| it.is_folder).unwrap();
        assert_eq!(file.change, Some(ChangeKind::Deleted));
        assert_eq!(folder.change, None);
    }
}

#[test]
fn a_nested_repository_git_lists_with_its_slash_keeps_its_change_kind() {
    let listing = FileListing {
        untracked: strings(&["nested/"]),
        changes: vec![change("nested/", ChangeKind::Added, 0, 0)],
        ..FileListing::default()
    };
    let mut panel = Panel::new(listing, FilesPage::Changes);

    assert_eq!(panel.rows()[0].change, Some(ChangeKind::Added));
    panel.filter = "nest".to_owned();
    assert_eq!(panel.rows()[0].change, Some(ChangeKind::Added));
    assert_eq!(panel.rows()[0].path, "nested");
}

#[test]
fn a_deleted_file_the_index_no_longer_has_is_still_listed() {
    let listing = FileListing {
        changes: vec![change("old.txt", ChangeKind::Deleted, 0, 3)],
        ..FileListing::default()
    };

    let rows = Panel::new(listing, FilesPage::Files).rows();

    assert_eq!(rows[0].change, Some(ChangeKind::Deleted));
}

#[test]
fn a_modified_file_past_the_tracked_cap_still_lists() {
    let listing = FileListing {
        tracked: strings(&["a.txt"]),
        is_tracked_capped: true,
        changes: vec![change("past-cap.txt", ChangeKind::Modified, 1, 1)],
        ..FileListing::default()
    };

    assert_eq!(
        Panel::new(listing, FilesPage::Files).names(),
        ["a.txt", "past-cap.txt"]
    );
}

#[test]
fn a_file_a_sparse_checkout_left_off_disk_lists_but_does_not_open() {
    let listing = FileListing {
        tracked: strings(&["far.txt", "near.txt"]),
        not_checked_out: strings(&["far.txt"]),
        ..FileListing::default()
    };
    for filter in ["", "txt"] {
        let mut panel = Panel::new(listing.clone(), FilesPage::Files);
        panel.filter = filter.to_owned();
        let openable: Vec<bool> = panel.rows().iter().map(|it| it.is_openable).collect();
        assert_eq!(openable, [false, true], "{filter}");
    }
}

#[test]
fn a_path_that_is_not_utf8_lists_but_does_not_open() {
    let listing = FileListing {
        tracked: strings(&["caf\u{FFFD}.txt", "plain.txt"]),
        ..FileListing::default()
    };

    let openable: Vec<bool> = Panel::new(listing, FilesPage::Files)
        .rows()
        .iter()
        .map(|it| it.is_openable)
        .collect();

    assert_eq!(openable, [false, true]);
}

#[test]
fn what_git_ignores_lists_greyed_and_an_opened_ignored_folder_lists_what_is_on_disk() {
    let mut listing = fixture();
    listing.ignored = strings(&["node_modules/", "debug.log"]);
    let mut panel = Panel::new(listing, FilesPage::Files);
    panel.expanded = HashSet::from(["node_modules".to_owned()]);
    panel.read_ignored_folders =
        HashMap::from([("node_modules".to_owned(), folder_holding("left-pad", true))]);

    let rows = panel.rows();

    let ignored: Vec<(&str, bool)> = rows
        .iter()
        .filter(|it| it.is_ignored)
        .map(|it| (it.path.as_str(), it.is_folder))
        .collect();
    assert_eq!(
        ignored,
        [
            ("node_modules", true),
            ("node_modules/left-pad", true),
            ("debug.log", false)
        ]
    );
    assert!(
        !rows
            .iter()
            .find(|it| it.path == "README.md")
            .unwrap()
            .is_ignored
    );
}

#[test]
fn a_file_untracked_into_an_opened_ignored_folder_lists_once_and_greyed_under_a_filter() {
    let listing = FileListing {
        ignored: strings(&["dist/"]),
        changes: vec![change("dist/keep.txt", ChangeKind::Deleted, 0, 1)],
        ..FileListing::default()
    };
    let mut panel = Panel::new(listing, FilesPage::Files);
    panel.expanded = HashSet::from(["dist".to_owned()]);
    panel.read_ignored_folders =
        HashMap::from([("dist".to_owned(), folder_holding("keep.txt", false))]);
    panel.filter = "keep".to_owned();

    let rows = panel.rows();

    let [kept] = rows.as_slice() else {
        panic!("{rows:?}");
    };
    assert_eq!(kept.path, "dist/keep.txt");
    assert_eq!(kept.change, Some(ChangeKind::Deleted));
    assert!(kept.is_ignored);
}

#[test]
fn a_filter_leaves_out_a_shut_folders_file_read_from_disk() {
    let listing = FileListing {
        ignored: strings(&["node_modules/"]),
        ..FileListing::default()
    };
    let mut panel = Panel::new(listing, FilesPage::Files);
    panel.read_ignored_folders = HashMap::from([(
        "node_modules".to_owned(),
        folder_holding("\u{301}pad.js", false),
    )]);
    panel.filter = "pad".to_owned();

    assert!(panel.rows().is_empty());
}

#[test]
fn an_ignored_or_unopenable_name_is_faint_an_unchanged_file_quiet_and_a_change_strong() {
    let mut listing = fixture();
    listing.ignored = strings(&["debug.log"]);
    listing.tracked.push("caf\u{FFFD}".to_owned());
    let rows = Panel::new(listing, FilesPage::Files).rows();
    let emphasis = |path: &str| rows.iter().find(|it| it.path == path).unwrap().emphasis();

    assert_eq!(emphasis("debug.log"), RowEmphasis::Faint);
    assert_eq!(emphasis("caf\u{FFFD}"), RowEmphasis::Faint);
    assert_eq!(emphasis("README.md"), RowEmphasis::Quiet);
    assert_eq!(emphasis("new.txt"), RowEmphasis::Strong);
    assert_eq!(emphasis("Sources"), RowEmphasis::Strong);
}

#[test]
fn a_path_fifteen_hundred_folders_deep_builds_one_row_per_folder() {
    let path = vec!["a"; 1500].join("/");
    let listing = FileListing {
        changes: vec![change(&path, ChangeKind::Added, 1, 0)],
        ..FileListing::default()
    };
    let rows = Panel::new(listing, FilesPage::Changes).rows();

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].depth, 1);
}

#[test]
fn the_changed_count_takes_each_path_once_and_a_new_file_listed_twice_reads_added() {
    let mut listing = fixture();
    listing
        .changes
        .push(change("new.txt", ChangeKind::Deleted, 0, 2));
    let changes = FileTreeChanges::new(&listing.changes);

    assert_eq!(changes.count(), 2);
    assert_eq!(changes.get("new.txt").unwrap().kind, ChangeKind::Added);
}

#[test]
fn a_file_taken_out_of_the_index_but_left_on_disk_counts_both_its_entries_lines() {
    let removed = change("kept.txt", ChangeKind::Deleted, 0, 2);
    let new = change("kept.txt", ChangeKind::Added, 2, 0);
    let unscored = FileChange {
        lines: FileLines::Unscored,
        ..new.clone()
    };
    let counted = |changes: [&FileChange; 2]| {
        let listing = FileListing {
            changes: changes.into_iter().cloned().collect(),
            ..FileListing::default()
        };
        let totals = FileTreeChanges::new(&listing.changes).line_totals();
        let rows = Panel::new(listing, FilesPage::Changes).rows();
        (rows[0].lines, totals)
    };

    assert_eq!(
        counted([&removed, &new]),
        (Some(LineCounts::new(2, 2)), LineCounts::new(2, 2))
    );
    assert_eq!(
        counted([&new, &removed]),
        (Some(LineCounts::new(2, 2)), LineCounts::new(2, 2))
    );
    assert_eq!(
        counted([&removed, &unscored]),
        (Some(LineCounts::new(0, 2)), LineCounts::new(0, 2))
    );
}

#[test]
fn every_folder_above_a_change_holds_it_and_one_listed_with_its_slash_holds_none_of_its_own() {
    let changes = FileTreeChanges::new(&[
        change("a/b/c.txt", ChangeKind::Added, 1, 0),
        change("a/d.txt", ChangeKind::Added, 1, 0),
        change("e.txt", ChangeKind::Added, 1, 0),
        change("f/new/", ChangeKind::Added, 0, 0),
    ]);

    let folders: Vec<&String> = changes.folders_holding_changes().iter().collect();

    assert_eq!(folders, ["a", "a/b", "f"]);
}

fn vendor_read() -> Arc<FileListing> {
    Arc::new(FileListing {
        tracked: strings(&["inner", "lib.rs", "src/gone.rs"]),
        submodules: strings(&["inner"]),
        untracked: strings(&["new.rs", "clone/"]),
        changes: vec![
            change("lib.rs", ChangeKind::Modified, 1, 0),
            change("src/gone.rs", ChangeKind::Deleted, 0, 2),
            change("old.rs", ChangeKind::Deleted, 0, 4),
        ],
        ..FileListing::default()
    })
}

#[test]
fn an_opened_submodule_lists_its_own_files_marked_with_its_own_changes() {
    let mut panel = Panel::new(fixture(), FilesPage::Files);
    panel.expanded = HashSet::from(["vendor".to_owned()]);
    panel.read_repositories = HashMap::from([("vendor".to_owned(), vendor_read())]);

    let rows = panel.rows();

    let start = rows.iter().position(|it| it.path == "vendor").unwrap();
    assert!(rows[start].is_expanded);
    let inside: Vec<(&str, usize, bool, Option<ChangeKind>)> = rows[start + 1..start + 7]
        .iter()
        .map(|it| (it.path.as_str(), it.depth, it.is_repository, it.change))
        .collect();
    assert_eq!(
        inside,
        [
            ("vendor/clone", 1, true, None),
            ("vendor/inner", 1, true, None),
            ("vendor/src", 1, false, None),
            ("vendor/lib.rs", 1, false, Some(ChangeKind::Modified)),
            ("vendor/new.rs", 1, false, None),
            ("vendor/old.rs", 1, false, Some(ChangeKind::Deleted)),
        ]
    );
    assert_eq!(rows[start + 4].lines, Some(LineCounts::new(1, 0)));
}

#[test]
fn a_submodules_changes_hold_no_dot_and_stay_out_of_the_changes_page() {
    let mut files = Panel::new(fixture(), FilesPage::Files);
    files.expanded = HashSet::from(["vendor".to_owned()]);
    files.read_repositories = HashMap::from([("vendor".to_owned(), vendor_read())]);
    let src = files
        .rows()
        .into_iter()
        .find(|it| it.path == "vendor/src")
        .unwrap();
    assert!(!src.shows_change_dot);

    let mut changes = Panel::new(fixture(), FilesPage::Changes);
    changes.read_repositories = files.read_repositories;
    assert!(
        !changes
            .rows()
            .iter()
            .any(|it| it.path.starts_with("vendor/"))
    );
}

#[test]
fn a_shut_submodule_lists_nothing_read_from_it_even_under_a_filter() {
    let mut panel = Panel::new(fixture(), FilesPage::Files);
    panel.read_repositories = HashMap::from([("vendor".to_owned(), vendor_read())]);

    assert!(!panel.rows().iter().any(|it| it.path.starts_with("vendor/")));
    panel.filter = "lib".to_owned();
    assert!(panel.rows().is_empty());
    panel.expanded = HashSet::from(["vendor".to_owned()]);
    let paths: Vec<String> = panel.rows().into_iter().map(|it| it.path).collect();
    assert_eq!(paths, ["vendor/lib.rs"]);
}

fn folder_holding(name: &str, is_folder: bool) -> Arc<FolderContents> {
    let entry = FolderEntry {
        name: name.to_owned(),
        is_folder,
    };
    Arc::new(FolderContents {
        entries: vec![entry],
        linked_path: None,
    })
}

#[test]
fn a_filter_finds_what_an_open_folder_read_holds_though_a_plain_folder_above_it_is_shut() {
    let listing = FileListing {
        tracked: strings(&["libs/vendor", "web/index.js"]),
        submodules: strings(&["libs/vendor"]),
        ignored: strings(&["web/dist/"]),
        ..FileListing::default()
    };
    let read = FileListing {
        tracked: strings(&["src/lib.rs"]),
        not_checked_out: strings(&["src/lib.rs"]),
        changes: vec![change("src/lib.rs", ChangeKind::Modified, 1, 0)],
        ..FileListing::default()
    };
    let mut panel = Panel::new(listing, FilesPage::Files);
    panel.read_repositories = HashMap::from([("libs/vendor".to_owned(), Arc::new(read))]);
    panel.read_ignored_folders = HashMap::from([
        ("web/dist".to_owned(), folder_holding("lib", true)),
        ("web/dist/lib".to_owned(), folder_holding("lib.js", false)),
    ]);
    panel.expanded = HashSet::from(["libs/vendor", "web/dist", "web/dist/lib"].map(str::to_owned));
    panel.filter = "lib.".to_owned();

    let rows = panel.rows();

    let found: Vec<(&str, Option<ChangeKind>, bool)> = rows
        .iter()
        .map(|it| (it.path.as_str(), it.change, it.is_openable))
        .collect();
    assert_eq!(
        found,
        [
            ("libs/vendor/src/lib.rs", Some(ChangeKind::Modified), false),
            ("web/dist/lib/lib.js", None, true),
        ]
    );
    panel.filter.clear();
    assert_eq!(panel.names(), ["libs", "web"]);
}

#[test]
fn a_filter_leaves_out_what_an_open_folder_holds_inside_a_shut_one_read_too() {
    let listing = FileListing {
        tracked: strings(&["vendor"]),
        submodules: strings(&["vendor"]),
        ignored: strings(&["web/dist/"]),
        ..FileListing::default()
    };
    let inner = FileListing {
        tracked: strings(&["lib.rs"]),
        ..FileListing::default()
    };
    let mut panel = Panel::new(listing, FilesPage::Files);
    panel.read_repositories = HashMap::from([
        ("vendor".to_owned(), vendor_read()),
        ("vendor/inner".to_owned(), Arc::new(inner)),
    ]);
    panel.read_ignored_folders =
        HashMap::from([("web/dist/lib".to_owned(), folder_holding("lib.js", false))]);
    panel.expanded = HashSet::from(["vendor/inner", "web/dist/lib"].map(str::to_owned));
    panel.filter = "lib.".to_owned();

    assert!(panel.rows().is_empty());
}

#[test]
fn only_the_file_whose_tab_is_in_front_is_shown_not_a_folder_of_its_path() {
    let listing = FileListing {
        changes: vec![
            change("docs", ChangeKind::Deleted, 0, 1),
            change("docs/x.md", ChangeKind::Added, 1, 0),
        ],
        ..FileListing::default()
    };
    let rows = Panel::new(listing, FilesPage::Files).rows();

    let shown: Vec<(&str, bool)> = rows
        .iter()
        .map(|it| (it.path.as_str(), it.is_shown(Some("docs"))))
        .collect();
    assert_eq!(shown, [("docs", false), ("docs", true)]);
    assert!(!rows[1].is_shown(None));
}

#[test]
fn an_opened_submodule_a_filter_matches_says_it_is_open() {
    let mut panel = Panel::new(fixture(), FilesPage::Files);
    panel.expanded = HashSet::from(["vendor".to_owned()]);
    panel.filter = "vend".to_owned();

    let vendor = panel
        .rows()
        .into_iter()
        .find(|it| it.path == "vendor")
        .unwrap();

    assert!(vendor.is_expanded);
}
