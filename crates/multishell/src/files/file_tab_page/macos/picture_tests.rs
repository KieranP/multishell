use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{TestAppContext, VisualTestContext};
use image::ImageFormat;
use multishell_core::model::settings::FileTabRendering;
use multishell_platform::web_page::take_page_pictures;
use multishell_platform::when_capturable;

use super::super::tests::{choose, tab_showing};
use super::tests::{edited_text, the_page};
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

#[gpui::test]
fn a_shot_waits_for_its_pages_picture_and_goes_without_one_that_does_not_come(
    cx: &mut TestAppContext,
) {
    let (_folder, _tab, cx) = tab_showing("README.md", edited_text(), cx);
    assert_eq!(shots_asked(cx).get(), 1);
    choose(FileTabRendering::Rendered, cx);
    let page = the_page(cx);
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
