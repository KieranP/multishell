use super::*;

#[test]
fn a_page_painted_in_bands_is_the_page_painted_whole() {
    let page = TestPage::markdown(
        "# Title\n\nSome *text* and `code`.\n\n```rust\nfn main() {}\n```\n\n- a\n- b\n\n> quoted\n",
    );
    let whole = page.painted_whole();

    let mut joined = Vec::new();
    for top in (0..whole.height).step_by(64) {
        joined.extend(
            page.paint(PageArea {
                left: 0,
                top,
                width: whole.width,
                height: 64.min(whole.height - top),
            })
            .bgra,
        );
    }

    assert!(joined == whole.bgra);
}

#[test]
fn a_page_is_painted_over_the_themes_background_past_its_end() {
    let page = TestPage::markdown("text");
    let PageSize { width, height } = page.lay_out(VIEWPORT);

    let past = page.paint(PageArea {
        left: 0,
        top: height + 10,
        width,
        height: 20,
    });

    assert!(
        past.bgra
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| *pixel == [1, 1, 1, 255])
    );
}

#[test]
fn a_page_is_laid_out_again_at_another_width_and_scale() {
    let page = TestPage::markdown(&"some words to wrap ".repeat(100));
    let wide = page.lay_out(VIEWPORT);

    let narrow = page.lay_out(PageViewport {
        width: 400,
        ..VIEWPORT
    });
    let sharp = page.lay_out(PageViewport {
        width: 1600,
        height: 1200,
        scale: 2.0,
        ..VIEWPORT
    });

    assert!(narrow.height > wide.height * 3 / 2, "{narrow:?} {wide:?}");
    assert_eq!(sharp.width, 1600);
    assert!(sharp.height.abs_diff(wide.height * 2) <= 4, "{sharp:?}");
}

#[test]
fn wide_code_scrolls_in_its_own_box_and_does_not_widen_the_page() {
    let page = TestPage::markdown(&format!("```\n{}\n```\n", "wide ".repeat(400)));

    assert_eq!(page.lay_out(VIEWPORT).width, VIEWPORT.width);
}

#[test]
fn a_dropped_pages_thread_ends_though_an_image_is_still_awaited() {
    let (ended, when_ended) = mpsc::channel::<()>();
    let (hold, held) = mpsc::channel();
    let page = DrawnPage::open(
        markdown_page("![](a.png)", &plain_style(true)),
        "README.md",
        &[],
        move |_, reply| drop(hold.send(reply)),
        move || {
            let _ = ended.send(());
        },
    )
    .unwrap();
    wait(page.lay_out(VIEWPORT)).unwrap();
    let reply = held.recv().unwrap();

    drop(page);

    assert_eq!(when_ended.recv(), Err(mpsc::RecvError));
    reply.answer(Some(red_png(1, 1)));
}
