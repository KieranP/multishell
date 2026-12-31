use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point};
use multishell_daemon::{DiffLine, FileContent, FileRead, LineKind};
use multishell_ui::autoscroll::AUTOSCROLL_INTERVAL;

use super::super::diff_view::row_height;
use super::super::file_reads::Coloring;
use super::super::notice::Notice;
use super::item_geometry::rows_across;
use super::reads::content_of;
use super::tests::{in_gutter, land, patched, path, tab_of};
use super::*;
use crate::words::t;

const IMAGE: &str = "art/logo.png";

fn land_read(
    view: &Entity<AllChangesTab>,
    content: FileContent,
    is_file_gone: bool,
    cx: &mut VisualTestContext,
) {
    let read = FileRead {
        content,
        is_file_gone,
        change: None,
    };
    let (content, _) = content_of(
        read,
        &path(0),
        Coloring {
            is_waited_for: true,
            split_rule: None,
        },
    );
    view.update(cx, |view, cx| {
        view.land_read(&path(0), content, is_file_gone, cx);
    });
    cx.run_until_parked();
}

fn drawn(view: &Entity<AllChangesTab>, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |view, _| match &view.files[0].content {
        Content::Rows(rows) => rows
            .unified
            .iter()
            .map(|row| format!("{:?} {}", row.kind, row.text))
            .collect(),
        Content::Notice(notice) => vec![notice.text.clone()],
        Content::Unread | Content::PastRowCap => Vec::new(),
    })
}

fn uncolored(text: &str) -> (Option<Content>, Option<Vec<DiffLine>>) {
    let line = DiffLine::new(LineKind::Context, Some(1), Some(1), text);
    let read = FileRead {
        content: FileContent::Text {
            lines: vec![line],
            marks_staging: false,
            has_mode_change: false,
        },
        is_file_gone: false,
        change: None,
    };
    let coloring = Coloring {
        is_waited_for: false,
        split_rule: None,
    };
    content_of(read, "a.rs", coloring)
}

#[gpui::test]
fn a_file_first_read_shows_its_text_before_its_colours(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![Content::Unread], cx);
    let colored_ranges = |view: &AllChangesTab| view.file_rows(0).unwrap().unified[0].spans.len();

    view.update(cx, |view, cx| {
        let (content, lines) = uncolored("fn first() {}");
        view.land_read(&path(0), content, false, cx);
        assert_eq!(colored_ranges(view), 0);
        view.color_rows(path(0), lines.unwrap(), None, cx);
    });
    cx.run_until_parked();

    assert!(view.read_with(cx, |view, _| colored_ranges(view)) > 0);
}

#[gpui::test]
fn colours_of_a_text_no_longer_shown_are_dropped(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![Content::Unread], cx);

    view.update(cx, |view, cx| {
        let (first, lines) = uncolored("fn first() {}");
        view.land_read(&path(0), first, false, cx);
        view.color_rows(path(0), lines.unwrap(), None, cx);
        view.land_read(&path(0), uncolored("fn second() {}").0, false, cx);
    });
    cx.run_until_parked();

    assert_eq!(drawn(&view, cx), ["Context fn second() {}"]);
}

#[gpui::test]
fn a_file_deleted_after_it_was_read_keeps_its_last_text_over_every_later_read(
    cx: &mut TestAppContext,
) {
    let (view, cx) = tab_of(vec![patched(&[" kept", "-old", "+edited"])], cx);

    for _ in 0..2 {
        land_read(&view, FileContent::Missing, true, cx);

        assert_eq!(drawn(&view, cx), ["Context kept", "Context edited"]);
    }
}

#[gpui::test]
fn a_read_git_could_not_answer_keeps_the_files_rows_until_it_comes_back_from_a_deletion(
    cx: &mut TestAppContext,
) {
    let (view, cx) = tab_of(vec![patched(&[" a", "+b"])], cx);

    land_read(&view, FileContent::Unreadable, false, cx);
    assert_eq!(drawn(&view, cx), ["Context a", "Added b"]);

    land_read(&view, FileContent::Missing, true, cx);
    land_read(&view, FileContent::Unreadable, true, cx);
    assert_eq!(drawn(&view, cx), ["Context a", "Context b"]);

    land_read(&view, FileContent::Unreadable, false, cx);
    assert_eq!(drawn(&view, cx), [Notice::unreadable().text]);
}

#[gpui::test]
fn an_image_shows_its_notice_as_it_is_listed_and_is_never_owed_a_read(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(Vec::new(), cx);
    let owed = |cx: &mut VisualTestContext| {
        view.update(cx, |view, _| {
            view.read_queue.note_listed();
            view.read_queue.next_reads(|_| true, |_| false, usize::MAX)
        })
    };

    land(&[IMAGE.to_owned(), path(1)], &view, cx);
    let notice = t!("all-changes-image");
    assert_eq!(drawn(&view, cx), [notice]);
    assert_eq!(owed(cx), [path(1)]);

    view.update(cx, |view, cx| {
        let every_file = FilesChanged {
            worktree: view.worktree.clone(),
            paths: None,
        };
        view.hear_change(&every_file, cx);
    });
    assert_eq!(owed(cx), [path(1)]);
}

fn offset_of_the_first_file(view: &Entity<AllChangesTab>, cx: &mut VisualTestContext) -> f32 {
    view.read_with(cx, |view, _| {
        let (_, width) = rows_across(view.list.viewport_bounds());
        view.offset_x(0, width)
    })
}

fn furthest_offset_of_the_first_file(
    view: &Entity<AllChangesTab>,
    cx: &mut VisualTestContext,
) -> f32 {
    view.read_with(cx, |view, _| {
        let (_, width) = rows_across(view.list.viewport_bounds());
        view.sideways_limit(0, width)
    })
}

#[gpui::test]
fn a_selection_grown_past_the_edge_by_keys_shows_the_end_that_moved(cx: &mut TestAppContext) {
    let wide = format!("+{}", "x".repeat(600));
    let (view, cx) = tab_of(vec![patched(&[&wide])], cx);

    cx.simulate_keystrokes("shift-end");
    cx.run_until_parked();
    let at_the_end = offset_of_the_first_file(&view, cx);
    let furthest = furthest_offset_of_the_first_file(&view, cx);
    assert!(at_the_end > 100.0 && at_the_end <= furthest, "{at_the_end}");

    cx.simulate_keystrokes("shift-home");
    cx.run_until_parked();
    assert_eq!(offset_of_the_first_file(&view, cx), 0.0);
}

#[gpui::test]
fn a_drag_held_past_the_side_scrolls_that_files_text(cx: &mut TestAppContext) {
    let wide = format!("+{}", "x".repeat(600));
    let (view, cx) = tab_of(vec![patched(&[&wide]), patched(&[&wide])], cx);
    let from = in_gutter(&view, 0, 0, cx);
    let past_the_side = view.read_with(cx, |view, _| {
        point(view.list.viewport_bounds().right() + px(30.0), from.y)
    });

    cx.simulate_mouse_down(
        from + point(px(80.0), px(0.0)),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.simulate_mouse_move(past_the_side, MouseButton::Left, Modifiers::none());
    for _ in 0..3 {
        cx.executor().advance_clock(AUTOSCROLL_INTERVAL);
        cx.run_until_parked();
    }

    assert_eq!(offset_of_the_first_file(&view, cx), 3.0 * row_height(12.0));
    assert_eq!(
        view.read_with(cx, |view, _| view.offsets_x.get(&path(1)).copied()),
        None
    );
}
