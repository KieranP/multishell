use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{TestAppContext, VisualTestContext};
use image::ImageFormat;
use multishell_core::model::settings::FileTabRendering;
use multishell_platform::web_page::take_page_pictures;
use multishell_platform::{capture_window, when_capturable};
use multishell_webview::PageEvent;

use super::super::tests::{choose, tab_showing};
use super::tests::{edited_text, tell, the_page};
use crate::app::log_error;
use crate::files::image_copies::tests::encoded;

fn shots_asked(cx: &mut VisualTestContext) -> Rc<Cell<usize>> {
    let shots = Rc::new(Cell::new(0));
    let taken = shots.clone();
    let page = cx.debug_bounds("rendered-page");
    cx.update(|window, cx| {
        when_capturable(window, log_error, cx, move |window, cx| {
            let pictures = take_page_pictures(window, cx);
            assert!(pictures.iter().all(|(place, _)| Some(*place) == page));
            taken.set(1 + pictures.len());
        });
    });
    cx.run_until_parked();
    shots
}

/// The test window has no pixels to read back, so this asks after the frame drawn for them.
fn is_cover_captured(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        let _no_pixels = capture_window(window, cx);
    });
    cx.debug_bounds("page-cover").is_some()
}

#[gpui::test]
fn a_shot_waits_for_its_pages_picture_and_goes_without_one_that_does_not_come(
    cx: &mut TestAppContext,
) {
    let (_folder, _tab, cx) = tab_showing("README.md", edited_text(), cx);
    assert_eq!(shots_asked(cx).get(), 1);
    choose(FileTabRendering::Rendered, cx);
    let page = the_page(cx);
    tell(PageEvent::Painted, &page, cx);
    let picture = encoded(2, 2, ImageFormat::Png);

    let shot = shots_asked(cx);
    assert_eq!(shot.get(), 0);
    let [ask] = page.take_pictures_asked().try_into().unwrap();
    ask.send(picture).unwrap();
    cx.run_until_parked();
    assert_eq!(shot.get(), 2);

    let stuck = shots_asked(cx);
    let _unanswered = page.take_pictures_asked();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(stuck.get(), 0);
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(stuck.get(), 1);
}

#[gpui::test]
fn a_shot_waits_for_its_page_to_draw_or_load_and_goes_without_one_that_does_neither(
    cx: &mut TestAppContext,
) {
    let (_folder, _tab, cx) = tab_showing("README.md", edited_text(), cx);
    choose(FileTabRendering::Rendered, cx);
    let page = the_page(cx);

    let blank = shots_asked(cx);
    assert!(page.take_pictures_asked().is_empty());
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert_eq!(blank.get(), 1);

    let mut shot = shots_asked(cx);
    assert!(is_cover_captured(cx));
    for drawn in [PageEvent::Loaded, PageEvent::Painted] {
        assert!(page.take_pictures_asked().is_empty());
        tell(drawn, &page, cx);
        let [ask] = page.take_pictures_asked().try_into().unwrap();
        ask.send(encoded(2, 2, ImageFormat::Png)).unwrap();
        cx.run_until_parked();
        assert_eq!(shot.get(), 2);
        assert!(!is_cover_captured(cx));

        tell(PageEvent::ProcessEnded, &page, cx);
        shot = shots_asked(cx);
    }
}
