use multishell_git::{ChangeKind, FileChange, FileLines};
use multishell_ui::nodes_for_test::SpokenNodes;

use super::*;

fn spoken_on(page: PanelPage, panel: &mut PanelWindow) -> SpokenNodes {
    panel.cx.update(|cx| set_page(page, cx));
    panel.cx.run_until_parked();
    let mut visual = gpui::VisualTestContext::from_window(panel.window.into(), &panel.cx);
    SpokenNodes::of(&mut visual)
}

fn list(changes: Vec<FileChange>, panel: &mut PanelWindow) {
    panel.update(|panel, cx| {
        let (_, state) = panel.shown_state_mut().unwrap();
        let tracked = changes.iter().map(|it| it.path.clone()).collect();
        let listing = FileListing {
            tracked,
            changes,
            ..FileListing::default()
        };
        state.listing = Some(LandedListing::new(listing, ChangesSince::Head));
        state.built_rows = None;
        cx.notify();
    });
}

fn modified(path: &str, insertions: usize, deletions: usize) -> FileChange {
    FileChange {
        path: path.to_owned(),
        kind: ChangeKind::Modified,
        lines: FileLines::Counted {
            insertions,
            deletions,
        },
    }
}

#[test]
fn a_filtered_file_says_its_folder_its_change_and_its_lines() {
    let mut panel = panel_window();
    list(vec![modified("src/a.rs", 2, 1)], &mut panel);
    panel.update(|panel, cx| panel.set_filter("a.rs", cx));

    let spoken = spoken_on(PanelPage::Changes, &mut panel);

    let row = "file a.rs, in src, modified, 2 lines added, 1 line removed";
    let found = spoken.labelled(row);
    assert_eq!(found.len(), 1, "{:?}", spoken.labels("Button"));
    assert_eq!(found[0].role, "Button");
    assert_eq!(found[0].actions, ["Click"]);
    let footer = "1 changed file · +2 \u{2212}1";
    assert!(spoken.values("Label").contains(&footer));
}

#[test]
fn a_collapsed_folder_says_it_is_one_and_that_it_holds_changes() {
    let mut panel = panel_window();
    list(vec![modified("src/a.rs", 2, 1)], &mut panel);

    let spoken = spoken_on(PanelPage::Files, &mut panel);

    let row = "folder src, collapsed, holds changes";
    assert_eq!(
        spoken.labelled(row).len(),
        1,
        "{:?}",
        spoken.labels("Button")
    );
}

#[test]
fn the_change_scope_is_a_named_group_of_which_one_is_on() {
    let mut panel = panel_window();

    let spoken = spoken_on(PanelPage::Changes, &mut panel);

    assert_eq!(
        spoken.labels("RadioGroup"),
        ["What changes are counted against"]
    );
    assert_eq!(spoken.labelled("Modified")[0].toggled, "True");
    assert_eq!(spoken.labelled("Branch")[0].toggled, "False");
}

#[test]
fn a_search_says_each_file_with_its_count_each_line_with_its_text_and_which_is_selected() {
    let mut panel = panel_window();
    panel.cx.update(|cx| set_page(PanelPage::Search, cx));
    panel.begin_search("foo");
    panel.land("foo", found(&[("src/a.rs", 4), ("b.rs", 7)]));
    panel.update(|panel, cx| {
        let (_, state) = panel.shown_state_mut().unwrap();
        state.search.select(HitId {
            path: "src/a.rs".to_owned(),
            line: 4,
        });
        cx.notify();
    });

    let spoken = spoken_on(PanelPage::Search, &mut panel);

    let buttons = spoken.labels("Button");
    for row in [
        "file a.rs, in src, expanded, 1 match",
        "Line 4, foo, selected",
        "file b.rs, expanded, 1 match",
        "Line 7, foo",
    ] {
        assert!(buttons.contains(&row), "{row} in {buttons:?}");
    }
}

#[test]
fn a_search_option_says_whether_it_is_on() {
    let mut panel = panel_window();
    panel.update(|panel, _| {
        let (_, state) = panel.shown_state_mut().unwrap();
        state.search.query.matches_case = true;
    });

    let spoken = spoken_on(PanelPage::Search, &mut panel);

    assert_eq!(spoken.labelled("Match Case")[0].toggled, "True");
    assert_eq!(spoken.labelled("Whole Word")[0].toggled, "False");
}

#[test]
fn a_page_with_nothing_to_list_reads_what_it_says_instead() {
    let mut panel = panel_window();

    let spoken = spoken_on(PanelPage::Search, &mut panel);

    let read = spoken.values("Label");
    let detail = "Every file git tracks or would add. Files git ignores are left out.";
    for text in ["Search main", detail] {
        assert!(read.contains(&text), "{text} in {read:?}");
    }
}

#[test]
fn the_search_prompt_keeps_a_worktrees_name_to_one_line_where_it_fits() {
    let mut panel = panel_window();
    let mut prompt_of = |name: &str| {
        panel.cx.update(|cx| {
            change(cx, |store| {
                store.set_custom_name(&WorktreeId::new(REPOSITORY), Some(name));
            });
        });
        let spoken = spoken_on(PanelPage::Search, &mut panel);
        let read = spoken.values("Label");
        let prompt = read.iter().find(|it| it.starts_with("Search "));
        (*prompt.unwrap()).to_owned()
    };
    let too_wide = "fix/login-".repeat(20);

    assert_eq!(prompt_of("fix/a-b"), "Search fix/\u{2060}a-\u{2060}b");
    assert_eq!(prompt_of(&too_wide), format!("Search {too_wide}"));
}
