//! Find in a tab with no rows drawn: before its first read, and over a notice or an image.

use gpui::{Entity, TestAppContext, VisualTestContext};
use multishell_ui::components::find_bar::MatchCount;

use super::super::image_copies::tests::encoded;
use super::tests::{bind_the_find_field, is_tab_focused, selected_text, show_rows, shown_tab};
use super::*;
use crate::find::HasFindBar;

fn tab_with(shown: Shown, cx: &mut TestAppContext) -> (Entity<FileTab>, &mut VisualTestContext) {
    let (view, cx) = shown_tab(cx);
    bind_the_find_field(cx);
    view.update(cx, |view, cx| {
        view.shown = shown;
        cx.notify();
    });
    cx.run_until_parked();
    (view, cx)
}

fn is_find_focused(view: &Entity<FileTab>, cx: &mut VisualTestContext) -> bool {
    view.update_in(cx, |view, window, cx| {
        view.is_find_field_focused(window, cx)
    })
}

fn is_bar_drawn(cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds("find-bar").is_some()
}

#[gpui::test]
fn find_opened_before_the_first_read_counts_nothing_then_searches_the_rows_that_land(
    cx: &mut TestAppContext,
) {
    let (view, cx) = tab_with(Shown::Nothing, cx);

    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("points");

    assert!(is_bar_drawn(cx) && is_find_focused(&view, cx));
    view.read_with(cx, |view, cx| {
        assert_eq!(view.find_bar_text(), Some("points"));
        assert_eq!(view.find_count(cx), None);
    });

    show_rows(&view, &[" other", " points = 1", " points += 2"], cx);

    let count = view.read_with(cx, |view, cx| view.find_count(cx));
    assert_eq!(
        count,
        Some(MatchCount {
            selected: Some(0),
            total: 2,
        })
    );
    assert_eq!(selected_text(&view, cx).as_deref(), Some("points"));
    assert!(is_find_focused(&view, cx));
}

fn found_points(cx: &mut TestAppContext) -> (Entity<FileTab>, &mut VisualTestContext) {
    let (view, cx) = shown_tab(cx);
    bind_the_find_field(cx);
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("points");
    assert!(is_bar_drawn(cx) && is_find_focused(&view, cx));
    (view, cx)
}

fn land(view: &Entity<FileTab>, built: Built, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| {
        view.land(built, false, cx);
        cx.notify();
    });
    cx.run_until_parked();
}

fn image() -> Built {
    let png = encoded(2, 2, image::ImageFormat::Png);
    let on_disk = Some(multishell_daemon::ImageBytes(png));
    let committed = multishell_daemon::CommittedImage::Absent;
    let read = multishell_daemon::FileRead {
        content: multishell_daemon::FileContent::Image { on_disk, committed },
        is_file_gone: false,
        change: None,
    };
    let svg = gpui::SvgRenderer::new(Arc::new(()));
    let coloring = super::super::file_reads::Coloring {
        is_waited_for: true,
        split_rule: None,
    };
    super::super::file_reads::built(read, "logo.png", None, &svg, coloring).0
}

#[gpui::test]
fn a_notice_keeps_the_find_without_its_bar_and_the_rows_after_it_bring_the_bar_back(
    cx: &mut TestAppContext,
) {
    let (view, cx) = found_points(cx);

    land(&view, Built::Notice(Notice::binary(3)), cx);

    assert!(!is_bar_drawn(cx));
    assert!(is_tab_focused(&view, cx));
    view.read_with(cx, |view, _| {
        assert_eq!(view.find_bar_text(), Some("points"));
    });

    show_rows(&view, &[" other", " points = 1"], cx);

    assert!(is_bar_drawn(cx) && is_tab_focused(&view, cx));
    let count = view.read_with(cx, |view, cx| view.find_count(cx));
    assert_eq!(count.map(|count| count.total), Some(1));
}

#[gpui::test]
fn find_asked_for_over_a_notice_takes_the_keyboard_once_rows_bring_its_bar(
    cx: &mut TestAppContext,
) {
    for is_keyboard_kept in [true, false] {
        let (view, cx) = tab_with(Shown::Notice(Notice::binary(3)), cx);
        cx.simulate_keystrokes("cmd-f");
        cx.run_until_parked();
        assert!(!is_bar_drawn(cx) && is_tab_focused(&view, cx));
        if !is_keyboard_kept {
            cx.update(|window, cx| window.blur(cx));
        }

        show_rows(&view, &[" points = 1"], cx);

        assert!(is_bar_drawn(cx));
        assert_eq!(is_find_focused(&view, cx), is_keyboard_kept);
    }
}

#[gpui::test]
fn an_image_that_lands_closes_the_find_and_its_field_gives_the_tab_the_keyboard(
    cx: &mut TestAppContext,
) {
    let (view, cx) = found_points(cx);

    land(&view, image(), cx);

    assert!(view.read_with(cx, |view, _| matches!(view.shown, Shown::Image(_))));
    assert!(!is_bar_drawn(cx) && is_tab_focused(&view, cx));
    assert!(view.read_with(cx, |view, _| view.find_bar_text().is_none()));

    show_rows(&view, &[" points = 1"], cx);
    assert!(!is_bar_drawn(cx));
}
