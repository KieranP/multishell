use std::cell::Cell;
use std::io::Cursor;
use std::rc::Rc;
use std::time::Duration;

use gpui::{TestAppContext, VisualTestContext, px};
use image::{ImageFormat, RgbaImage};
use multishell_core::model::settings::FileTabRendering;

use super::super::tests::{choose, tab_showing};
use super::tests::{edited_text, the_page};
use crate::platform::web_page::take_page_pictures;
use crate::screenshot::when_capturable;

fn shots_asked(cx: &mut VisualTestContext) -> Rc<Cell<usize>> {
    let shots = Rc::new(Cell::new(0));
    let taken = shots.clone();
    cx.update(|window, cx| {
        when_capturable(window, cx, move |window, cx| {
            let pictures = take_page_pictures(window, cx);
            assert!(
                pictures
                    .iter()
                    .all(|(bounds, _)| bounds.size.width > px(0.0))
            );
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
    let mut picture = Vec::new();
    RgbaImage::new(2, 2)
        .write_to(&mut Cursor::new(&mut picture), ImageFormat::Png)
        .unwrap();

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
