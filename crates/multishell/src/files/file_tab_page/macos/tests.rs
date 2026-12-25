use std::rc::Rc;
use std::time::Duration;

use gpui::{Focusable, Modifiers, TestAppContext, VisualTestContext};
use multishell_core::model::settings::FileTabRendering;
use multishell_daemon::LineKind;
use multishell_platform::{beeps_for_test, opened_urls_for_test};
use multishell_ui::components::text_field::{Copy, SelectAll};
use multishell_webview::{PageEvent, PageLink};

use super::super::tests::{choose, edited_rows, rows, tab_showing};
use super::*;
use multishell_platform::web_page::{FakePage, PageRequest, web_pages_for_test};

pub(super) fn edited_text() -> Shown {
    Shown::Text(Arc::new(edited_rows()))
}

fn release_dropped_entities(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|_, _| ());
}

fn pages(cx: &mut VisualTestContext) -> Vec<Rc<FakePage>> {
    release_dropped_entities(cx);
    cx.update(|_, cx| web_pages_for_test(cx))
}

pub(super) fn the_page(cx: &mut VisualTestContext) -> Rc<FakePage> {
    let [page] = pages(cx).try_into().ok().unwrap();
    page
}

pub(super) fn tell(event: PageEvent, page: &FakePage, cx: &mut VisualTestContext) {
    page.tell(event);
    cx.run_until_parked();
}

pub(super) fn put_up(shown: Shown, tab: &Entity<FileTab>, cx: &mut VisualTestContext) {
    tab.update(cx, |tab, cx| {
        tab.shown = shown;
        cx.notify();
    });
    cx.run_until_parked();
}

#[gpui::test]
fn the_rendered_side_loads_the_files_page_and_covers_it_until_it_is_drawn(cx: &mut TestAppContext) {
    let (_folder, tab, cx) = tab_showing("docs/README.md", edited_text(), cx);
    assert!(pages(cx).is_empty());
    let read_cost = tab.read_with(cx, |tab, _| tab.read_pace.last_cost);

    choose(FileTabRendering::Rendered, cx);

    let page = the_page(cx);
    assert_eq!(page.path, "docs/README.md");
    let [PageRequest::Load(html)] = &page.take_asked()[..] else {
        panic!("not one load");
    };
    assert!(html.contains(">New</h1>") && !html.contains("Old"));
    assert!(tab.read_with(cx, |tab, _| tab.read_pace.last_cost) > read_cost);

    for is_first in [true, false] {
        assert!(cx.debug_bounds("page-cover").is_some());
        let drawn = if is_first {
            PageEvent::Painted
        } else {
            PageEvent::Loaded
        };
        tell(drawn, &page, cx);
        assert!(cx.debug_bounds("page-cover").is_none());
        tell(PageEvent::ProcessEnded, &page, cx);
    }
}

#[gpui::test]
fn a_changed_file_loads_again_where_it_was_scrolled_and_one_marked_afresh_does_not(
    cx: &mut TestAppContext,
) {
    let (_folder, tab, cx) = tab_showing("README.md", edited_text(), cx);
    choose(FileTabRendering::Rendered, cx);
    let page = the_page(cx);
    tell(PageEvent::Loaded, &page, cx);
    tell(PageEvent::Scrolled(120.0), &page, cx);
    assert_eq!(page.take_asked().len(), 1);

    let committed = rows(&[(LineKind::Context, "# New"), (LineKind::Context, "points")]);
    put_up(Shown::Text(Arc::new(committed)), &tab, cx);
    assert_eq!(page.take_asked(), []);

    let changed = rows(&[(LineKind::Context, "# New"), (LineKind::Added, "more")]);
    put_up(Shown::Text(Arc::new(changed)), &tab, cx);
    assert!(matches!(&page.take_asked()[..], [PageRequest::Load(html)] if html.contains("more")));
    tell(PageEvent::Loaded, &page, cx);
    assert_eq!(page.take_asked(), [PageRequest::ScrollTo(120.0)]);
}

#[gpui::test]
fn a_page_is_let_go_of_on_the_source_side_by_a_hidden_tab_and_over_a_notice(
    cx: &mut TestAppContext,
) {
    let (_folder, tab, cx) = tab_showing("README.md", edited_text(), cx);
    choose(FileTabRendering::Rendered, cx);
    assert_eq!(pages(cx).len(), 1);
    choose(FileTabRendering::Source, cx);
    assert!(pages(cx).is_empty());

    choose(FileTabRendering::Rendered, cx);
    assert_eq!(pages(cx).len(), 1);
    put_up(Shown::Nothing, &tab, cx);
    assert!(pages(cx).is_empty());

    put_up(edited_text(), &tab, cx);
    assert_eq!(pages(cx).len(), 1);
    tab.update(cx, |tab, cx| {
        tab.set_in_front(true, cx);
        tab.set_in_front(false, cx);
    });
    assert!(pages(cx).is_empty());
}

#[gpui::test]
fn a_page_comes_back_where_it_was_left_from_its_source_and_from_hiding(cx: &mut TestAppContext) {
    let (_folder, tab, cx) = tab_showing("README.md", edited_text(), cx);
    choose(FileTabRendering::Rendered, cx);
    tell(PageEvent::Scrolled(120.0), &the_page(cx), cx);

    for is_hidden in [false, true] {
        if is_hidden {
            tab.update(cx, |tab, cx| {
                tab.set_in_front(true, cx);
                tab.set_in_front(false, cx);
            });
            put_up(edited_text(), &tab, cx);
        } else {
            choose(FileTabRendering::Source, cx);
            choose(FileTabRendering::Rendered, cx);
        }
        let page = the_page(cx);
        page.take_asked();
        tell(PageEvent::Loaded, &page, cx);
        assert_eq!(page.take_asked(), [PageRequest::ScrollTo(120.0)]);
    }
}

#[gpui::test]
fn a_link_opens_by_the_clicked_link_rule(cx: &mut TestAppContext) {
    let (_folder, _tab, cx) = tab_showing("README.md", edited_text(), cx);
    choose(FileTabRendering::Rendered, cx);
    let page = the_page(cx);
    let opened = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| (opened_urls_for_test(cx), beeps_for_test(cx)))
    };
    let web = "https://example.com/".to_owned();

    let link = PageLink::WebPage(web.clone());
    tell(PageEvent::LinkClicked(link), &page, cx);
    assert_eq!(opened(cx), (vec![web.clone()], 0));

    tell(PageEvent::LinkClicked(PageLink::Refused), &page, cx);
    assert_eq!(opened(cx), (vec![web], 1));
}

#[gpui::test]
fn the_tabs_keyboard_goes_to_its_page_and_comes_back_with_the_rows(cx: &mut TestAppContext) {
    let (_folder, tab, cx) = tab_showing("README.md", edited_text(), cx);
    let tab_has_it = |cx: &mut VisualTestContext| {
        tab.update_in(cx, |tab, window, cx| {
            tab.focus_handle(cx).is_focused(window)
        })
    };
    let page_has_it = |cx: &mut VisualTestContext| {
        tab.update_in(cx, |tab, window, cx| {
            tab.page
                .as_ref()
                .is_some_and(|it| it.has_keyboard(window, cx))
        })
    };
    choose(FileTabRendering::Rendered, cx);
    assert!(!page_has_it(cx));

    tab.update_in(cx, |tab, window, cx| {
        window.focus(&tab.focus_handle(cx), cx);
    });
    cx.run_until_parked();
    assert!(page_has_it(cx));

    choose(FileTabRendering::Source, cx);
    assert!(tab_has_it(cx));
}

#[gpui::test]
fn copy_and_select_all_are_the_pages_own(cx: &mut TestAppContext) {
    let (_folder, _tab, cx) = tab_showing("README.md", edited_text(), cx);
    choose(FileTabRendering::Rendered, cx);
    let page = the_page(cx);
    page.take_asked();
    let on_the_page = cx.debug_bounds("web-page").unwrap().center();
    cx.simulate_click(on_the_page, Modifiers::none());

    cx.dispatch_action(SelectAll);
    cx.dispatch_action(Copy);
    cx.executor().advance_clock(Duration::from_secs(1));

    assert_eq!(
        page.take_asked(),
        [PageRequest::SelectAll, PageRequest::CopySelection]
    );
}
