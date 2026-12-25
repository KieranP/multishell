use multishell_core::model::worktree::WorktreeId;
use std::sync::Arc;

use gpui::{Entity, TestAppContext, VisualTestContext};
use multishell_core::model::review_comment::DiffSide;
use multishell_core::model::settings::{ChangeScope, FileTabLayout};
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_git::ChangeKind;
use multishell_ui::nodes_for_test::{SpokenNode, SpokenNodes};

use super::all_changes::{AllChangesTab, ChangedFile, Content};
use super::diff::diff_rows::tests::patched_rows;
use super::file_tab::tests::{show_rows, shown_tab};
use super::file_tab::{FileTab, Shown};
use super::file_tab_cards::tests::open_composer_for_test;
use super::notice::Notice;
use super::review::test_support::{WORKTREE, add_comment_on, list_the_worktree};
use crate::files_panel::ListedChange;
use crate::find::HasFindBar;
use crate::review_comments::change_comments;
use crate::workspace_state::change;

const CHANGED: [&str; 4] = [" kept", "-old", "+new", " last"];

fn lines_read(spoken: &SpokenNodes) -> Vec<String> {
    let is_line = |value: &&str| value.contains("line ") && value.contains(": ");
    let lines = spoken.values("Label").into_iter().filter(is_line);
    lines.map(str::to_owned).collect()
}

fn only<'a>(spoken: &'a SpokenNodes, label: &str) -> &'a SpokenNode {
    let found = spoken.labelled(label);
    assert_eq!(found.len(), 1, "{label}");
    found[0]
}

#[gpui::test]
fn each_row_of_a_file_is_read_with_its_number_and_what_changed(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    show_rows(&view, &CHANGED, cx);

    let spoken = SpokenNodes::of(cx);

    let mut read = lines_read(&spoken);
    read.sort_unstable();
    assert_eq!(
        read,
        [
            "Added, line 2: new",
            "Removed, was line 2: old",
            "line 1: kept",
            "line 3: last",
        ]
    );
}

#[gpui::test]
fn split_reads_a_line_both_sides_share_once(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    cx.update(|_, cx| change(cx, |store| store.set_file_tab_layout(FileTabLayout::Split)));
    show_rows(&view, &CHANGED, cx);

    let spoken = SpokenNodes::of(cx);

    assert_eq!(lines_read(&spoken).len(), 4, "{:?}", lines_read(&spoken));
}

fn said_of_the_step(view: &Entity<FileTab>, cx: &mut VisualTestContext) -> Vec<String> {
    view.update(cx, |view, cx| view.step_change(CycleDirection::Next, cx));
    cx.run_until_parked();
    let spoken = SpokenNodes::of(cx);
    let twice = |line: &String, all: &[String]| all.iter().filter(|it| *it == line).count() == 2;
    let all = lines_read(&spoken);
    let mut said: Vec<String> = all.iter().filter(|it| twice(it, &all)).cloned().collect();
    said.dedup();
    said
}

#[gpui::test]
fn a_step_to_a_change_announces_its_first_line(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    show_rows(&view, &[" a", "-b", "+B", " c", "+d"], cx);

    assert_eq!(said_of_the_step(&view, cx), ["Removed, was line 2: b"]);
    assert_eq!(said_of_the_step(&view, cx), ["Added, line 4: d"]);
}

#[gpui::test]
fn the_find_bar_says_which_match_is_selected(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    view.update_in(cx, |view, window, cx| {
        view.show_find_text("points", window, cx);
    });
    cx.run_until_parked();

    let spoken = SpokenNodes::of(cx);

    let read = spoken.values("Label");
    assert!(read.contains(&"match 1 of 2"), "{read:?}");
}

#[gpui::test]
fn the_bar_reads_the_files_path_and_counts_and_names_its_switches(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    view.update(cx, |view, _| view.set_width(900.0));
    show_rows(&view, &CHANGED, cx);

    let spoken = SpokenNodes::of(cx);

    let read = spoken.values("Label");
    for text in ["a.rs", "1 line added, 1 line removed"] {
        assert!(read.contains(&text), "{text} in {read:?}");
    }
    assert_eq!(spoken.labels("RadioGroup"), ["How changes are shown"]);
    assert_eq!(only(&spoken, "Unified").toggled, "True");
    assert_eq!(only(&spoken, "Split").toggled, "False");
}

#[gpui::test]
fn a_notice_in_place_of_a_files_rows_is_read(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let notice = Notice::missing();
    let text = notice.text.clone();
    view.update(cx, |view, cx| {
        view.shown = Shown::Notice(notice);
        cx.notify();
    });

    let spoken = SpokenNodes::of(cx);

    assert!(spoken.values("Label").contains(&text.as_str()));
}

#[gpui::test]
fn a_comments_card_reads_its_text_and_the_lines_it_quotes(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    show_rows(&view, &[" changed since"], cx);
    let (side, scope) = (DiffSide::OnDisk, ChangeScope::Modified);
    let id = add_comment_on("a.rs", side, scope, 1, "as it was", cx);
    cx.update(|_, cx| {
        change_comments(&WorktreeId::new(WORKTREE), cx, |comments| {
            let comment = comments.iter_mut().find(|it| it.id == id).unwrap();
            comment.note_lines_changed();
        })
    });
    cx.run_until_parked();

    let spoken = SpokenNodes::of(cx);

    assert_eq!(only(&spoken, "Line 1, Lines changed").role, "Group");
    let read = spoken.values("Label");
    let quote = "When you wrote it, the lines read: as it was";
    for text in ["Guard it.", quote] {
        assert!(read.contains(&text), "{text} in {read:?}");
    }
}

#[gpui::test]
fn the_composer_names_its_lines_its_field_and_its_buttons(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    open_composer_for_test(&view, cx);

    let spoken = SpokenNodes::of(cx);

    assert_eq!(only(&spoken, "Comment on line 1").role, "Group");
    assert_eq!(
        only(&spoken, "What should the agent change here?").role,
        "MultilineTextInput"
    );
    assert_eq!(only(&spoken, "Cancel").actions, ["Click"]);
    assert!(only(&spoken, "Add comment").actions.is_empty());
}

fn all_changes_of<'a>(
    files: &[(&str, &[&str])],
    cx: &'a mut VisualTestContext,
) -> (Entity<AllChangesTab>, &'a mut VisualTestContext) {
    let (view, cx) = cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::new(WORKTREE), cx));
    view.update(cx, |view, cx| {
        let changed = files.iter().map(|(path, lines)| ChangedFile {
            change: ListedChange {
                path: (*path).to_owned(),
                kind: ChangeKind::Modified,
                lines: Some((1, 1)),
            },
            content: Content::Rows(Arc::new(patched_rows(lines))),
            is_file_gone: false,
        });
        view.has_listed = true;
        view.files = changed.collect();
        view.rebuild(cx);
    });
    cx.run_until_parked();
    (view, cx)
}

#[gpui::test]
fn a_fold_is_a_button_that_says_how_many_lines_it_hides_and_which(cx: &mut TestAppContext) {
    let (_, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    let mut lines = vec![" same"; 20];
    lines.push("+new");
    let (_, cx) = all_changes_of(&[("a.rs", &lines)], cx);

    let spoken = SpokenNodes::of(cx);

    let buttons = spoken.labels("Button");
    let fold = buttons.iter().find(|it| it.contains("unchanged"));
    assert_eq!(fold, Some(&"Show 17 unchanged lines, lines 1\u{2013}17"));
}

#[gpui::test]
fn a_header_held_at_the_top_and_the_lists_own_under_it_are_read_as_one(cx: &mut TestAppContext) {
    let (_, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    let lines = [vec!["-old"], vec!["+new"; 300]].concat();
    let (view, cx) = all_changes_of(&[("a.rs", &lines), ("b.rs", &lines)], cx);
    let held = "file a.rs, modified, 300 lines added, 1 line removed";
    for offset in [1.0, 14.0, 27.0, 400.0] {
        view.update(cx, |view, cx| {
            view.list.scroll_to(gpui::ListOffset {
                item_ix: 1,
                offset_in_item: gpui::px(0.0),
            });
            view.list.scroll_by(gpui::px(offset));
            cx.notify();
        });
        cx.run_until_parked();

        let spoken = SpokenNodes::of(cx);

        assert_eq!(spoken.labelled(held).len(), 1, "{offset} down");
    }
}

#[gpui::test]
fn all_changes_says_each_file_its_change_and_its_buttons_and_reads_its_lines(
    cx: &mut TestAppContext,
) {
    let (_, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    let files: [(&str, &[&str]); 2] = [("src/a.rs", &CHANGED), ("b.rs", &CHANGED)];
    let (view, cx) = all_changes_of(&files, cx);

    let spoken = SpokenNodes::of(cx);

    let first = "file a.rs, in src, modified, 1 line added, 1 line removed";
    assert_eq!(only(&spoken, first).role, "Group");
    for button in ["Collapse File", "Open File"] {
        let found = spoken.labelled(button);
        assert_eq!(found.len(), 2, "{button}");
        assert!(found.iter().all(|it| it.role == "Button"));
    }
    let read = spoken.values("Label");
    for text in ["All changes", "2 files"] {
        assert!(read.contains(&text), "{text} in {read:?}");
    }
    assert_eq!(lines_read(&spoken).len(), 2 * 4);

    view.update(cx, |view, cx| view.step_change(CycleDirection::Next, cx));
    cx.run_until_parked();

    let stepped = lines_read(&SpokenNodes::of(cx));
    let removed = stepped.iter().filter(|it| it.starts_with("Removed"));
    assert_eq!(removed.count(), 3);
}
