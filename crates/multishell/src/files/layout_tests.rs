use std::path::PathBuf;
use std::sync::Arc;

use gpui::{Bounds, Pixels, TestAppContext, VisualTestContext};
use multishell_daemon::ChangeKind;

use super::all_changes::{AllChangesTab, ChangedFile, Content, Item};
use super::diff_rows::tests::patched_rows;
use super::file_tab::Shown;
use super::file_tab::tests::{show_rows, shown_tab};
use super::file_tab_view::{BAR_HEIGHT, layout_segments, step_buttons_width};
use super::notice::Notice;
use super::review::test_support::{WORKTREE, list_the_worktree};
use crate::appearance::Appearance;
use crate::components::segmented_control::segmented_control_width;
use crate::files_panel::ListedChange;
use crate::git_state::line_count_words;
use crate::spoken::nodes_for_test::SpokenNodes;
use crate::text_width::line_width_in;

const CHANGED: [&str; 4] = [" kept", "-old", "+new", " last"];
/// What the test platform's text system advances a character of the bar's captions by.
const CAPTION_CHARACTER_WIDTH: f32 = 11.0 * 0.6;
const MANY_LINES: usize = 12_345;

fn bounds_of(selector: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds(selector).unwrap()
}

fn assert_near(found: impl Into<f32>, expected: f32) {
    let found = found.into();
    assert!((found - expected).abs() < 1.0, "{found} for {expected}");
}

fn many_lines_width() -> f32 {
    let (added, _) = line_count_words(MANY_LINES, 0);
    added.chars().count() as f32 * CAPTION_CHARACTER_WIDTH
}

#[gpui::test]
fn a_bars_switch_is_as_wide_as_its_words(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    view.update(cx, |view, _| view.set_width(900.0));
    show_rows(&view, &CHANGED, cx);

    let segment = bounds_of("segment Split", cx).size;

    let padding = 8.0;
    let words = "Split".len() as f32 * CAPTION_CHARACTER_WIDTH;
    assert_near(segment.width, words + 2.0 * padding);
    assert_near(segment.height, 18.0);
}

#[gpui::test]
fn a_bar_keeps_a_switch_and_the_arrows_the_room_they_are_drawn_in(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    view.update(cx, |view, _| view.set_width(900.0));
    show_rows(&view, &CHANGED, cx);

    let (kept_for_switch, kept_for_arrows) = cx.update(|window, cx| {
        let family = cx.global::<Appearance>().ui_font_family.clone();
        let segments = layout_segments(cx);
        let width_of = line_width_in(window, family);
        (
            segmented_control_width(&segments, 11.0, &width_of),
            step_buttons_width(),
        )
    });

    let drawn = |first, last, cx: &mut VisualTestContext| {
        let inset = 2.0;
        f32::from(bounds_of(last, cx).right() - bounds_of(first, cx).left()) + 2.0 * inset
    };
    let switch = drawn("segment Unified", "segment Split", cx);
    assert!((0.0..2.0).contains(&(kept_for_switch - switch)), "{switch}");
    assert_eq!(drawn("previous-change", "next-change", cx), kept_for_arrows);
}

#[gpui::test]
fn the_step_arrows_stand_apart_in_a_well_a_switchs_height(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    view.update(cx, |view, _| view.set_width(900.0));
    show_rows(&view, &CHANGED, cx);

    let previous = bounds_of("previous-change", cx);
    let next = bounds_of("next-change", cx);

    assert_near(next.left() - previous.right(), 2.0);
    let segment = bounds_of("segment Unified", cx);
    assert_eq!(previous.top(), segment.top());
    assert_eq!(previous.size.height, segment.size.height);
}

#[gpui::test]
fn a_notice_stands_at_the_tabs_top_left(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    view.update(cx, |view, cx| {
        view.shown = Shown::Notice(Notice::missing());
        cx.notify();
    });
    cx.run_until_parked();

    let notice = bounds_of("notice-text", cx);

    assert_near(notice.left(), 24.0);
    assert_near(notice.top(), BAR_HEIGHT + 40.0);
}

#[gpui::test]
fn a_bar_groups_the_digits_of_a_long_count(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    view.update(cx, |view, _| view.set_width(900.0));
    show_rows(&view, &vec!["+new"; MANY_LINES], cx);

    assert_near(bounds_of("line-counts", cx).size.width, many_lines_width());
}

fn all_changes_of(
    files: Vec<(Content, (usize, usize))>,
    cx: &mut VisualTestContext,
) -> (gpui::Entity<AllChangesTab>, &mut VisualTestContext) {
    let (view, cx) = cx.add_window_view(|_, cx| AllChangesTab::new(PathBuf::from(WORKTREE), cx));
    view.update(cx, |view, cx| {
        let changed = files.into_iter().enumerate();
        view.files = changed
            .map(|(index, (content, lines))| ChangedFile {
                change: ListedChange {
                    path: format!("f{index}.rs"),
                    kind: ChangeKind::Modified,
                    lines: Some(lines),
                },
                content,
                is_file_gone: false,
            })
            .collect();
        view.has_listed = true;
        view.rebuild(cx);
    });
    cx.run_until_parked();
    (view, cx)
}

#[gpui::test]
fn an_all_changes_header_is_a_bars_height_and_groups_a_long_count(cx: &mut TestAppContext) {
    let (_, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    let rows = Content::Rows(Arc::new(patched_rows(&CHANGED)));
    let (view, cx) = all_changes_of(vec![(rows, (MANY_LINES, 0))], cx);

    let header = view.read_with(cx, |view, _| view.list.bounds_for_item(0).unwrap());

    assert_near(header.size.height, BAR_HEIGHT);
    let counts = bounds_of("all-changes-counts 0", cx);
    assert_near(counts.size.width, many_lines_width());
}

#[gpui::test]
fn a_fold_and_a_notice_are_sized_by_the_interface_font_not_the_files(cx: &mut TestAppContext) {
    let (_, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    let mut lines = vec![" same"; 20];
    lines.push("+new");
    let folded = Content::Rows(Arc::new(patched_rows(&lines)));
    let noted = Content::Notice(Notice::missing());
    let (view, cx) = all_changes_of(vec![(folded, (1, 0)), (noted, (1, 0))], cx);

    let height_of = |is_wanted: fn(&Item) -> bool, cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| {
            let index = view.items.iter().position(is_wanted).unwrap();
            view.list.bounds_for_item(index).unwrap().size.height
        })
    };

    assert_near(height_of(|it| matches!(it, Item::Fold { .. }), cx), 26.0);
    assert_near(height_of(|it| matches!(it, Item::Notice { .. }), cx), 39.0);
}

#[gpui::test]
fn an_all_changes_tab_with_nothing_to_show_has_a_glyph_and_no_counts(cx: &mut TestAppContext) {
    let (_, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    let (_, cx) = all_changes_of(Vec::new(), cx);

    assert!(cx.debug_bounds("empty-page-glyph").is_some());
    assert_eq!(cx.debug_bounds("line-counts"), None);
}

#[gpui::test]
fn an_all_changes_tab_reading_its_first_list_shows_a_spinner(cx: &mut TestAppContext) {
    let (_, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    let (view, cx) = all_changes_of(Vec::new(), cx);
    view.update(cx, |view, cx| {
        view.has_listed = false;
        cx.notify();
    });
    cx.run_until_parked();

    let spoken = SpokenNodes::of(cx);

    assert_eq!(spoken.labels("ProgressIndicator"), ["Reading\u{2026}"]);
    assert_eq!(cx.debug_bounds("empty-page-glyph"), None);
}
