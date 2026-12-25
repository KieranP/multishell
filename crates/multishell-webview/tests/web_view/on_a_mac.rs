mod open_page;

use std::future::{pending, ready};
use std::panic::catch_unwind;
use std::process::exit;
use std::time::Duration;

use multishell_webview::{
    CodeFace, CodeFamily, CodeFont, PageColor, PageColors, PageEvent, PageImage, PageKind,
    PageLink, PageStyle, PageView, TypedImage, page_address, window_page,
};

use objc2::rc::autoreleasepool;
use url::Url;

use open_page::{OpenPage, answer};

const PAGE: &str = "docs/guide.md";
/// No font has it, so a page that draws it has it from the page alone.
const FACE_FAMILY: &str = "Multishell Test Mono";
static FACES: [CodeFace; 1] = [CodeFace {
    is_bold: false,
    is_italic: false,
    truetype: include_bytes!("../../../multishell-ui/resources/fonts/JetBrainsMono-Regular.ttf"),
}];

type Test = (&'static str, fn());

macro_rules! tests {
    ($($test:ident,)*) => {
        &[$((concat!("web_view::", stringify!($test)), $test)),*]
    };
}

const TESTS: &[Test] = tests![
    no_script_of_the_pages_runs_and_the_apps_is_out_of_its_reach,
    a_clicked_link_is_told_of_and_leaves_the_page_up,
    a_link_for_a_new_window_is_followed_and_one_within_the_page_scrolls,
    a_navigation_no_one_clicked_goes_nowhere_and_tells_nothing,
    a_settled_scroll_is_told_once_and_can_be_put_back_after_a_reload,
    select_all_takes_the_whole_page,
    a_page_whose_process_ended_loads_again,
    a_bundled_face_draws_only_where_the_page_carries_it,
    a_dropped_view_tells_nothing_more,
    a_loaded_page_has_told_its_text_with_a_wrapped_phrase_whole,
    matches_are_marked_by_utf16_place_with_the_selected_one_apart,
    a_selected_match_is_scrolled_to_down_the_page_and_along_a_wide_block,
    a_picture_shows_the_page_where_it_is_scrolled_with_no_window,
    a_page_asks_for_its_images_and_draws_those_it_is_given,
    an_image_stopped_by_a_reload_or_a_drop_is_answered_nothing,
    a_reload_asks_for_a_worktree_image_again,
    an_svg_sized_by_its_view_box_alone_fills_the_page_in_its_own_shape,
    an_svg_that_gives_its_size_keeps_it,
    a_markdown_page_wider_than_its_text_centres_it,
    no_view_is_made_off_the_main_thread,
];

/// Those whose names hold one of `arguments`, or all where none is a name, as Rust's runner.
pub(super) fn run(arguments: impl Iterator<Item = String>) {
    let (flags, names): (Vec<_>, Vec<_>) = arguments.partition(|it| it.starts_with('-'));
    let is_asked = |test: &str| names.is_empty() || names.iter().any(|name| test.contains(name));
    let asked: Vec<&Test> = TESTS.iter().filter(|(name, _)| is_asked(name)).collect();
    if flags.iter().any(|it| it == "--list") {
        for (name, _) in &asked {
            println!("{name}: test");
        }
        println!("\n{} tests, 0 benchmarks", asked.len());
        return;
    }
    println!("\nrunning {} tests", asked.len());
    let mut failed = 0;
    for (name, test) in &asked {
        let passed = catch_unwind(|| autoreleasepool(|_| test())).is_ok();
        failed += usize::from(!passed);
        println!("test {name} ... {}", if passed { "ok" } else { "FAILED" });
    }
    let result = if failed == 0 { "ok" } else { "FAILED" };
    let passed = asked.len() - failed;
    println!("\ntest result: {result}. {passed} passed; {failed} failed\n");
    if failed > 0 {
        exit(1);
    }
}

fn style(family: CodeFamily<'_>) -> PageStyle {
    let gray = PageColor {
        red: 40,
        green: 40,
        blue: 40,
        alpha: 255,
    };
    let colors = PageColors {
        background: gray,
        code_background: gray,
        divider: gray,
        faint_text: gray,
        find_match: gray,
        link: gray,
        selection_background: gray,
        text: gray,
    };
    let code_font = CodeFont {
        family,
        joins_signs: true,
        size: 12.0,
    };
    PageStyle::new(colors, |_| gray, code_font)
}

fn open(markdown: &str) -> OpenPage {
    OpenPage::load(
        PAGE,
        &window_page(PageKind::Markdown, markdown, &style(CodeFamily::System)),
    )
}

fn click_the_link(page: &OpenPage) {
    page.run("document.querySelector('a').click()");
}

fn no_script_of_the_pages_runs_and_the_apps_is_out_of_its_reach() {
    let page = OpenPage::load(
        PAGE,
        "<body onload=\"document.title = 'ran'\"><p>Text</p>\
         <script>document.title = 'ran'</script></body>",
    );

    assert_eq!(page.run("return document.title || 'none'"), "none");
    let handlers = "return String(window.webkit?.messageHandlers?.multishell !== undefined)";
    assert_eq!(page.run(handlers), "true");
    assert_eq!(page.run_in_the_pages_own_world(handlers), "false");
}

fn a_clicked_link_is_told_of_and_leaves_the_page_up() {
    let web = "https://example.com/docs";
    for (written, link) in [
        (
            "../src/a%20b.rs",
            PageLink::WorktreeFile("src/a b.rs".into()),
        ),
        (web, PageLink::WebPage(web.into())),
        ("mailto:a@example.com", PageLink::Refused),
    ] {
        let page = open(&format!("[link]({written})"));
        click_the_link(&page);
        assert_eq!(page.next_event(), PageEvent::LinkClicked(link), "{written}");
        assert_eq!(page.run("return document.body.innerText.trim()"), "link");
    }
}

fn a_link_for_a_new_window_is_followed_and_one_within_the_page_scrolls() {
    let filler = "line\n\n".repeat(200);
    let page = open(&format!("[down](#end)\n\n{filler}\n\n# End"));
    click_the_link(&page);
    let PageEvent::Scrolled(offset) = page.next_event() else {
        panic!("the click scrolled nothing");
    };
    assert!(offset > 1000.0);
    assert_eq!(
        page.run("return location.href"),
        format!("{}#end", page_address(PAGE).unwrap())
    );

    let page = open("<a href=\"#end\" target=\"_blank\">down</a>");
    click_the_link(&page);
    let file = PageLink::WorktreeFile(PAGE.into());
    assert_eq!(page.next_event(), PageEvent::LinkClicked(file));
}

fn a_navigation_no_one_clicked_goes_nowhere_and_tells_nothing() {
    let refresh = "<meta http-equiv=\"refresh\" content=\"0;url=data:text/html,elsewhere\">";
    let page = OpenPage::load(PAGE, &format!("{refresh}<body><p>here</p></body>"));

    page.run("location.href = 'data:text/html,elsewhere'");
    let reload = page.events_within(Duration::from_millis(500));

    assert_eq!(reload, []);
    assert_eq!(page.run("return document.body.innerText.trim()"), "here");
    let address = page_address(PAGE).unwrap();
    assert_eq!(page.run("return location.href"), address.as_str());
}

fn a_settled_scroll_is_told_once_and_can_be_put_back_after_a_reload() {
    let text = "line\n\n".repeat(200);
    let page = open(&text);
    for offset in [100, 200, 300] {
        page.run(&format!("scrollTo(0, {offset})"));
    }
    let told = page.events_within(Duration::from_millis(500));
    assert_eq!(told, [PageEvent::Scrolled(300.0)]);

    page.reload(&window_page(
        PageKind::Markdown,
        &format!("{text}more"),
        &style(CodeFamily::System),
    ));
    assert_eq!(page.run("return String(scrollY)"), "0");
    page.view.scroll_to(300.0);

    assert_eq!(page.run("return String(scrollY)"), "300");
}

fn select_all_takes_the_whole_page() {
    let page = open("# Title\n\nand text");

    page.view.select_all();

    page.run("while (getSelection().isCollapsed) await new Promise((on) => setTimeout(on, 5))");
    let selected = page.run("return String(getSelection()).split(/\\s+/).join(' ').trim()");
    assert_eq!(selected, "Title and text");
}

fn a_page_whose_process_ended_loads_again() {
    let page = open("still here");

    page.kill_its_process();

    assert_eq!(page.next_event(), PageEvent::ProcessEnded);
    assert_eq!(page.next_event(), PageEvent::Loaded);
    let text = page.run("return document.body.innerText.trim()");
    assert_eq!(text, "still here");
}

fn a_bundled_face_draws_only_where_the_page_carries_it() {
    let width_in = |family| {
        let style = style(family);
        let page = OpenPage::load(
            PAGE,
            &window_page(PageKind::Markdown, "`0123456789`", &style),
        );
        page.run("await document.fonts.ready; return 'ready'");
        let width =
            page.run("return String(document.querySelector('code').getClientRects()[0].width)");
        width.parse::<f64>().unwrap()
    };

    let carried = width_in(CodeFamily::Bundled(FACE_FAMILY, &FACES));
    let named_alone = width_in(CodeFamily::Installed(FACE_FAMILY));

    // Ten of the face's 600-unit cells at 12 pt, inside two paddings of 0.4 em.
    assert!((carried - (72.0 + 9.6)).abs() < 0.1, "{carried}");
    assert!((carried - named_alone).abs() > 0.5, "{named_alone}");
}

fn a_dropped_view_tells_nothing_more() {
    let page = open(&"line\n\n".repeat(200));
    page.run("scrollTo(0, 100)");

    let told = page.told_once_dropped(Duration::from_millis(500));

    assert_eq!(told, []);
}

fn a_loaded_page_has_told_its_text_with_a_wrapped_phrase_whole() {
    let page = open("# Title\n\nthe page's\n*text* here");
    assert!(
        page.text().contains("the page's text here"),
        "{}",
        page.text()
    );

    page.reload(&window_page(
        PageKind::Markdown,
        "other",
        &style(CodeFamily::System),
    ));
    assert_eq!(page.text().trim(), "other");
}

fn marked(page: &OpenPage) -> String {
    page.run(
        "return ['multishell-find', 'multishell-find-selected']\
         .map((name) => [...CSS.highlights.get(name)].join(',')).join(' | ')",
    )
}

fn matches_are_marked_by_utf16_place_with_the_selected_one_apart() {
    let page = open("\u{1F600} one *two* one");
    let text = page.text();
    let units = |offset: usize| text[..offset].encode_utf16().count();
    let found: Vec<_> = text
        .match_indices("one")
        .map(|(at, one)| units(at)..units(at + one.len()))
        .collect();
    let across = units(text.find("two").unwrap())..found[1].end;

    page.view.paint_find(&found, Some(1), false);
    assert_eq!(marked(&page), "one | one");
    page.view.paint_find(&[across], None, true);
    assert_eq!(marked(&page), "two one | ");
    page.view.paint_find(&[], None, false);
    assert_eq!(marked(&page), " | ");
}

fn a_selected_match_is_scrolled_to_down_the_page_and_along_a_wide_block() {
    let wide = "x".repeat(400);
    let page = open(&format!("{}```\n{wide}end\n```", "line\n\n".repeat(200)));
    let at = page.text().find("end").unwrap();
    let end = at..at + 3;
    let found = std::slice::from_ref(&end);
    let scrolls = "const block = [...document.querySelectorAll('*')].find((it) => \
                   it.scrollLeft > 0 && it !== document.documentElement);\
                   return `${scrollY > 1000} ${block !== undefined}`";

    page.view.paint_find(found, Some(0), false);
    assert_eq!(page.run(scrolls), "false false");
    page.view.paint_find(found, Some(0), true);

    assert_eq!(page.run(scrolls), "true true");
}

fn a_picture_shows_the_page_where_it_is_scrolled_with_no_window() {
    let page = OpenPage::load(
        PAGE,
        "<body style='margin:0'><div style='height:400px;background:#f00'></div>\
         <div style='height:400px;background:#00f'></div></body>",
    );
    let shown = |page: &OpenPage| {
        let picture = image::load_from_memory(&page.picture()).unwrap().to_rgb8();
        assert_eq!(picture.width() * 400, picture.height() * 600);
        let [red, _, blue] = picture
            .get_pixel(picture.width() / 2, picture.height() / 2)
            .0;
        if red > blue { "red" } else { "blue" }
    };

    assert_eq!(shown(&page), "red");
    page.run("scrollTo(0, 400)");
    assert_eq!(shown(&page), "blue");
}

fn svg(width: u32) -> TypedImage {
    let text = format!("<svg xmlns='http://www.w3.org/2000/svg' width='{width}' height='9'/>");
    TypedImage::of_worktree_file(text.into_bytes())
}

fn drawn_widths(page: &OpenPage) -> String {
    page.run("return [...document.images].map((image) => image.naturalWidth).join(' ')")
}

fn a_page_asks_for_its_images_and_draws_those_it_is_given() {
    let html = window_page(
        PageKind::Markdown,
        "![a](../art/flow%201.png) ![b](https://img.example.com/b.svg) ![c](none.png)",
        &style(CodeFamily::System),
    );
    let page = OpenPage::begin(PAGE, &html);
    let asked = [
        (PageImage::Worktree("art/flow 1.png".into()), Some(svg(21))),
        (
            PageImage::Remote(Url::parse("https://img.example.com/b.svg").unwrap()),
            Some(svg(32)),
        ),
        (PageImage::Worktree("docs/none.png".into()), None),
    ];

    for request in page.next_images(asked.len()) {
        let (_, image) = asked
            .iter()
            .find(|(asked, _)| asked == request.image())
            .unwrap();
        assert!(answer(request, ready(image.clone())));
    }

    assert_eq!(page.next_event(), PageEvent::Loaded);
    assert_eq!(drawn_widths(&page), "21 32 0");
}

fn an_image_stopped_by_a_reload_or_a_drop_is_answered_nothing() {
    let html = window_page(
        PageKind::Markdown,
        "![a](a.png) ![b](b.png)",
        &style(CodeFamily::System),
    );
    let mut page = OpenPage::begin(PAGE, &html);
    for drops_the_view in [false, true] {
        let [late, unread] = page.next_images(2).try_into().ok().unwrap();
        let read_past_the_stop = async {
            if drops_the_view {
                page = OpenPage::load(PAGE, "<body>");
            } else {
                page.view.load("<body>");
                assert_eq!(page.next_event(), PageEvent::Loaded);
            }
            Some(svg(9))
        };
        assert!(answer(late, read_past_the_stop));
        assert!(answer(unread, pending()));
        page.view.load(&html);
    }
}

fn a_reload_asks_for_a_worktree_image_again() {
    let html = window_page(
        PageKind::Markdown,
        "![a](a.png)",
        &style(CodeFamily::System),
    );
    let page = OpenPage::begin(PAGE, &html);
    for width in [10, 20] {
        let [request] = page.next_images(1).try_into().ok().unwrap();
        assert!(answer(request, ready(Some(svg(width)))));
        assert_eq!(page.next_event(), PageEvent::Loaded);
        assert_eq!(drawn_widths(&page), width.to_string());
        page.view.load(&html);
    }
}

/// Left, top, right and bottom of what `selector` finds, then the page's width and height.
fn box_in(page: &OpenPage, selector: &str) -> [f64; 6] {
    let script = format!(
        "const box = document.querySelector('{selector}').getBoundingClientRect(); \
         return [box.left, box.top, box.right, box.bottom, innerWidth, innerHeight].join(' ')"
    );
    let numbers: Vec<f64> = page
        .run(&script)
        .split(' ')
        .map(|it| it.parse().unwrap())
        .collect();
    numbers.try_into().unwrap()
}

fn open_svg(attributes: &str) -> OpenPage {
    let svg = format!("<svg xmlns='http://www.w3.org/2000/svg' {attributes}/>");
    OpenPage::load(
        "logo.svg",
        &window_page(PageKind::Svg, &svg, &style(CodeFamily::System)),
    )
}

fn an_svg_sized_by_its_view_box_alone_fills_the_page_in_its_own_shape() {
    for (box_width, box_height) in [(16.0, 16.0), (1600.0, 400.0), (100.0, 900.0)] {
        let page = open_svg(&format!("viewBox='0 0 {box_width} {box_height}'"));

        let [left, top, right, bottom, width, height] = box_in(&page, "img");

        assert!(left >= 0.0 && top >= 0.0 && right <= width && bottom <= height);
        let (drawn_width, drawn_height) = (right - left, bottom - top);
        assert!((drawn_width / width).max(drawn_height / height) > 0.5);
        let shape = drawn_width / drawn_height;
        assert!((shape - box_width / box_height).abs() < 0.05, "{shape}");
    }
}

fn an_svg_that_gives_its_size_keeps_it() {
    let [left, top, right, bottom, ..] = box_in(&open_svg("width='40' height='20'"), "img");
    assert_eq!((right - left, bottom - top), (40.0, 20.0));

    let [left, _, right, ..] = box_in(&open_svg("width='200'"), "img");
    assert_eq!(right - left, 200.0);
}

fn a_markdown_page_wider_than_its_text_centres_it() {
    let page = open("Some text");
    page.widen_to(1400.0);

    let [left, _, right, _, width, _] = box_in(&page, "article");

    assert_eq!(width, 1400.0);
    assert!(left > 0.0);
    assert_eq!(left, width - right);
}

fn no_view_is_made_off_the_main_thread() {
    let is_made = std::thread::spawn(|| PageView::new(PAGE, |_| {}, |_| {}).is_some());
    assert!(!is_made.join().unwrap());
}
