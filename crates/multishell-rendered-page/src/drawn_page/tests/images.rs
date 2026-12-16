use super::*;

#[test]
fn a_2x_image_is_drawn_at_its_written_size_with_every_pixel_of_its_own() {
    let striped = png(80, 80, |x, _| {
        if x % 2 == 0 {
            [255, 0, 0, 255]
        } else {
            [0, 0, 255, 255]
        }
    });
    let html = markdown_page(
        "<img srcset=\"a.png, a@2x.png 2x\" src=\"a.png\" width=\"40\">",
        &plain_style(true),
    );
    let page = TestPage::open(
        html,
        Box::new(move |address| {
            (*address == ImageAddress::Worktree("a@2x.png".to_owned())).then(|| striped.clone())
        }),
    );
    let viewport = PageViewport {
        scale: 2.0,
        width: 1600,
        height: 1200,
        ..VIEWPORT
    };
    page.lay_out(viewport);
    page.arrivals.recv().unwrap();
    page.lay_out(viewport);

    let drawn = page.paint(PageArea {
        left: 64,
        top: 48,
        width: 82,
        height: 60,
    });

    let row: Vec<[u8; 4]> = (0..80).map(|x| drawn.at(x, 30)).collect();
    for pair in row.as_chunks::<2>().0 {
        assert_eq!(*pair, [RED, [255, 0, 0, 255]]);
    }
    assert_eq!(drawn.at(81, 30), [1, 1, 1, 255]);
}

#[test]
fn an_image_with_no_written_size_takes_its_1x_file_at_the_files_own_size() {
    let html = markdown_page(
        "<img srcset=\"a@2x.png 2x\" src=\"a.png\">",
        &plain_style(true),
    );

    let place = Places::of(
        &html,
        Box::new(|address| match address {
            ImageAddress::Worktree(path) if path == "a.png" => Some(red_png(40, 30)),
            _ => Some(red_png(80, 60)),
        }),
    );

    let image = place.of_element("img");
    assert_eq!((image.width, image.height), (40.0, 30.0));
}

#[test]
fn an_image_wider_than_the_page_shrinks_to_it_in_proportion() {
    let html = markdown_page("![](wide.png)", &plain_style(true));

    let place = Places::of(&html, Box::new(|_| Some(red_png(1472, 100))));

    let image = place.of_element("img");
    assert_eq!((image.width, image.height), (736.0, 50.0));
}

#[test]
fn every_kind_of_image_a_source_may_name_is_drawn() {
    let image = image::RgbImage::from_pixel(30, 20, image::Rgb([255, 0, 0]));
    for format in [
        image::ImageFormat::Bmp,
        image::ImageFormat::Gif,
        image::ImageFormat::Jpeg,
        image::ImageFormat::Png,
        image::ImageFormat::WebP,
    ] {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image.write_to(&mut bytes, format).unwrap();
        let bytes = bytes.into_inner();
        let place = Places::of(
            &markdown_page("![](a)", &plain_style(true)),
            Box::new(move |_| Some(bytes.clone())),
        );
        assert_eq!(place.of_element("img").width, 30.0, "{format:?}");
    }
}

#[test]
fn an_image_past_the_renderers_longest_side_is_left_out_and_the_page_still_drawn() {
    let too_wide = red_png(65_536, 1);
    let page = TestPage::open(
        markdown_page(
            "<img src=\"a.png\" width=\"100\" height=\"100\">\n\ntext",
            &plain_style(true),
        ),
        Box::new(move |_| Some(too_wide.clone())),
    );
    page.lay_out(VIEWPORT);
    page.arrivals.recv().unwrap();

    assert!(!page.painted_whole().has(RED));
}

#[test]
fn a_page_is_laid_out_around_an_image_that_comes_later() {
    let page = TestPage::open(
        markdown_page("![](a.png)", &plain_style(true)),
        Box::new(|_| Some(red_png(10, 500))),
    );
    let before = page.lay_out(VIEWPORT);
    page.arrivals.recv().unwrap();

    let after = page.lay_out(VIEWPORT);

    assert!(after.height >= before.height + 400, "{before:?} {after:?}");
    assert!(page.painted_whole().has(RED));
}

#[test]
fn an_svg_file_fits_the_tab_and_is_never_drawn_past_its_own_size() {
    let svg = |size: &str| {
        svg_page(
            &format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" {size}>\
                 <rect width=\"100%\" height=\"100%\" fill=\"#f00\"/></svg>"
            ),
            &plain_style(true),
        )
    };

    let small = Places::of(&svg("width=\"50\" height=\"40\""), Box::new(|_| None));
    let image = small.of_element("img");
    assert_eq!((image.width, image.height), (50.0, 40.0));

    let tall = Places::of(&svg("width=\"1000\" height=\"4000\""), Box::new(|_| None));
    let image = tall.of_element("img");
    assert!(image.y + image.height <= 600.0, "{}", image.height);
    assert!((image.height / image.width - 4.0).abs() < 0.01);
}

#[test]
fn a_page_the_renderer_fails_at_ends_its_own_thread_and_says_so() {
    use base64::Engine;
    let too_wide = base64::engine::general_purpose::STANDARD.encode(red_png(65_536, 1));
    let page = TestPage::without_images(svg_page(
        &format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"100\">\
             <image width=\"100\" height=\"100\" preserveAspectRatio=\"none\" \
             href=\"data:image/png;base64,{too_wide}\"/></svg>"
        ),
        &plain_style(true),
    ));
    page.lay_out(VIEWPORT);
    let area = PageArea {
        left: 0,
        top: 0,
        width: 800,
        height: 600,
    };

    assert_eq!(wait(page.page.paint(area)), Err(PageNotDrawn));
    assert_eq!(wait(page.page.lay_out(VIEWPORT)), Err(PageNotDrawn));
}
