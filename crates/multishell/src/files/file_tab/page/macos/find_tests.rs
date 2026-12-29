use std::ops::Range;

use gpui::{TestAppContext, VisualTestContext};
use multishell_core::model::settings::FileTabRendering;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_platform::web_page::{FakePage, PageRequest};
use multishell_webview::PageEvent;

use super::super::super::super::diff::diff_rows::tests::patched_rows;
use super::super::super::Shown;
use super::super::tests::{choose, tab_showing};
use super::tests::{edited_text, put_up, tell, the_page};
use super::*;
use crate::find::{HasFindBar, OpenFind};

fn find(text: &str, tab: &Entity<FileTab>, cx: &mut VisualTestContext) {
    tab.update_in(cx, |tab, window, cx| tab.show_find_text(text, window, cx));
    cx.run_until_parked();
}

fn step(direction: CycleDirection, tab: &Entity<FileTab>, cx: &mut VisualTestContext) {
    tab.update(cx, |tab, cx| tab.step_find(direction, cx));
    cx.run_until_parked();
}

fn total_and_selected(
    tab: &Entity<FileTab>,
    cx: &mut VisualTestContext,
) -> (Option<usize>, Option<usize>) {
    tab.read_with(cx, |tab, cx| {
        let report = tab.find_bar_report(cx).unwrap();
        assert_eq!(tab.find_count(cx).map(|it| it.total), report.total);
        (report.total, report.selected)
    })
}

fn load(text: &str, page: &FakePage, cx: &mut VisualTestContext) {
    tell(PageEvent::TextRead(text.to_owned()), page, cx);
    tell(PageEvent::Loaded, page, cx);
}

fn painted(matches: &[Range<usize>], selected: usize, reveals: bool) -> PageRequest {
    PageRequest::PaintFind {
        matches: matches.to_vec(),
        selected: Some(selected),
        reveals,
    }
}

#[gpui::test]
fn a_find_waits_for_the_pages_text_and_goes_to_its_first_match(cx: &mut TestAppContext) {
    let (_folder, tab, cx) = tab_showing("README.md", edited_text(), cx);
    choose(FileTabRendering::Rendered, cx);
    let page = the_page(cx);
    page.take_asked();

    find("one", &tab, cx);
    assert_eq!(total_and_selected(&tab, cx), (None, None));
    tell(
        PageEvent::TextRead("\u{1F600} One one".to_owned()),
        &page,
        cx,
    );
    assert_eq!(total_and_selected(&tab, cx), (Some(2), Some(0)));
    assert_eq!(page.take_asked(), []);

    tell(PageEvent::Loaded, &page, cx);

    assert_eq!(page.take_asked(), [painted(&[3..6, 7..10], 0, true)]);
}

#[gpui::test]
fn each_step_goes_to_its_match_even_the_only_one_and_a_closed_find_clears_the_marks(
    cx: &mut TestAppContext,
) {
    let (_folder, tab, cx) = tab_showing("README.md", edited_text(), cx);
    choose(FileTabRendering::Rendered, cx);
    let page = the_page(cx);
    load("a1 a2", &page, cx);
    find("a", &tab, cx);
    page.take_asked();

    step(CycleDirection::Next, &tab, cx);
    step(CycleDirection::Next, &tab, cx);
    find("a2", &tab, cx);
    step(CycleDirection::Previous, &tab, cx);
    let both = [0..1, 3..4];
    let only = 3..5;
    let only = std::slice::from_ref(&only);
    assert_eq!(
        page.take_asked(),
        [
            painted(&both, 1, true),
            painted(&both, 0, true),
            painted(only, 0, true),
            painted(only, 0, true),
        ]
    );

    tab.update_in(cx, |tab, window, cx| tab.close_find(window, cx));
    cx.run_until_parked();
    let cleared = PageRequest::PaintFind {
        matches: Vec::new(),
        selected: None,
        reveals: false,
    };
    assert_eq!(page.take_asked(), [cleared]);
}

#[gpui::test]
fn a_changed_file_counts_nothing_until_its_page_tells_and_keeps_the_nearest_match_unscrolled(
    cx: &mut TestAppContext,
) {
    let (_folder, tab, cx) = tab_showing("README.md", edited_text(), cx);
    choose(FileTabRendering::Rendered, cx);
    let page = the_page(cx);
    load("a1 a2 a3", &page, cx);
    find("a", &tab, cx);
    step(CycleDirection::Next, &tab, cx);
    assert_eq!(total_and_selected(&tab, cx), (Some(3), Some(1)));

    let changed = patched_rows(&[" # New", "+more"]);
    put_up(Shown::Text(Arc::new(changed)), &tab, cx);
    assert_eq!(total_and_selected(&tab, cx), (None, None));
    page.take_asked();
    load("a1 a2", &page, cx);

    assert_eq!(total_and_selected(&tab, cx), (Some(2), Some(1)));
    assert_eq!(page.take_asked(), [painted(&[0..1, 3..4], 1, false)]);
}

#[gpui::test]
fn a_hidden_tab_comes_back_to_its_match_and_a_switch_of_side_starts_over(cx: &mut TestAppContext) {
    let (_folder, tab, cx) = tab_showing("README.md", edited_text(), cx);
    choose(FileTabRendering::Rendered, cx);
    load("n1 n2 n3", &the_page(cx), cx);
    find("n", &tab, cx);
    step(CycleDirection::Next, &tab, cx);

    tab.update(cx, |tab, cx| {
        tab.set_in_front(true, cx);
        tab.set_in_front(false, cx);
    });
    cx.run_until_parked();
    assert_eq!(total_and_selected(&tab, cx), (None, None));
    put_up(edited_text(), &tab, cx);
    let page = the_page(cx);
    page.take_asked();
    load("n1 n2 n3", &page, cx);
    assert_eq!(total_and_selected(&tab, cx), (Some(3), Some(1)));
    let all = [0..1, 3..4, 6..7];
    assert_eq!(page.take_asked(), [painted(&all, 1, false)]);
    drop(page);

    choose(FileTabRendering::Source, cx);
    assert_eq!(total_and_selected(&tab, cx), (Some(2), Some(0)));
    choose(FileTabRendering::Rendered, cx);
    assert_eq!(total_and_selected(&tab, cx), (None, None));
    let page = the_page(cx);
    page.take_asked();
    load("n1 n2 n3", &page, cx);
    assert_eq!(page.take_asked(), [painted(&all, 0, true)]);
}

#[gpui::test]
fn the_find_bar_opens_over_a_page_and_takes_the_keyboard_from_it(cx: &mut TestAppContext) {
    let (_folder, tab, cx) = tab_showing("README.md", edited_text(), cx);
    choose(FileTabRendering::Rendered, cx);
    let on_the_page = cx.debug_bounds("web-page").unwrap().center();
    cx.simulate_click(on_the_page, gpui::Modifiers::none());

    cx.dispatch_action(OpenFind);
    cx.run_until_parked();

    let holders = tab.update_in(cx, |tab, window, cx| {
        assert!(tab.takes_find(cx) && tab.refusal_to_find(cx).is_none());
        let field = tab.find_field().unwrap();
        (
            gpui::Focusable::focus_handle(field, cx).is_focused(window),
            tab.page.as_ref().unwrap().has_keyboard(window, cx),
        )
    });
    assert_eq!(holders, (true, false));
}
