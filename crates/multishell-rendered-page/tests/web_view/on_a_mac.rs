mod open_page;

use std::time::Duration;

use multishell_rendered_page::{
    CodeFace, PageColor, PageColors, PageEvent, PageLink, PageStyle, PageView, markdown_page,
    page_address,
};

use open_page::OpenPage;

const PAGE: &str = "docs/guide.md";
/// No font has it, so a page that draws it has it from the page alone.
const FACE_FAMILY: &str = "Multishell Test Mono";
static FACES: [CodeFace; 1] = [CodeFace {
    is_bold: false,
    is_italic: false,
    truetype: include_bytes!("../../../multishell/resources/fonts/JetBrainsMono-Regular.ttf"),
}];

type Test = (&'static str, fn());

const TESTS: [Test; 10] = [
    (
        "web_view::no_script_of_the_pages_runs_and_the_apps_is_out_of_its_reach",
        no_script_of_the_pages_runs_and_the_apps_is_out_of_its_reach,
    ),
    (
        "web_view::a_clicked_link_is_told_of_and_leaves_the_page_up",
        a_clicked_link_is_told_of_and_leaves_the_page_up,
    ),
    (
        "web_view::a_link_for_a_new_window_is_followed_and_one_within_the_page_scrolls",
        a_link_for_a_new_window_is_followed_and_one_within_the_page_scrolls,
    ),
    (
        "web_view::a_navigation_no_one_clicked_goes_nowhere_and_tells_nothing",
        a_navigation_no_one_clicked_goes_nowhere_and_tells_nothing,
    ),
    (
        "web_view::a_settled_scroll_is_told_once_and_can_be_put_back_after_a_reload",
        a_settled_scroll_is_told_once_and_can_be_put_back_after_a_reload,
    ),
    (
        "web_view::select_all_takes_the_whole_page",
        select_all_takes_the_whole_page,
    ),
    (
        "web_view::a_page_whose_process_ended_loads_again",
        a_page_whose_process_ended_loads_again,
    ),
    (
        "web_view::a_bundled_face_draws_only_where_the_page_carries_it",
        a_bundled_face_draws_only_where_the_page_carries_it,
    ),
    (
        "web_view::a_dropped_view_tells_nothing_more",
        a_dropped_view_tells_nothing_more,
    ),
    (
        "web_view::no_view_is_made_off_the_main_thread",
        no_view_is_made_off_the_main_thread,
    ),
];

/// Those whose names hold one of `arguments`, or all where none is a name, as Rust's runner.
pub(super) fn run(arguments: impl Iterator<Item = String>) {
    let names: Vec<String> = arguments.filter(|it| !it.starts_with('-')).collect();
    let is_asked = |test: &str| names.is_empty() || names.iter().any(|name| test.contains(name));
    let asked: Vec<Test> = TESTS
        .into_iter()
        .filter(|(name, _)| is_asked(name))
        .collect();
    println!("\nrunning {} tests", asked.len());
    for (name, test) in &asked {
        objc2::rc::autoreleasepool(|_| test());
        println!("test {name} ... ok");
    }
    println!("\ntest result: ok. {} passed; 0 failed\n", asked.len());
}

fn style(code_family: Option<&str>, faces: &'static [CodeFace]) -> PageStyle {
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
    PageStyle::new(colors, |_| gray, code_family, faces, 12.0)
}

fn open(markdown: &str) -> OpenPage {
    OpenPage::load(PAGE, &markdown_page(markdown, &style(None, &[])))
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
        format!("{}#end", page_address(PAGE))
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
    assert_eq!(page.run("return location.href"), page_address(PAGE));
}

fn a_settled_scroll_is_told_once_and_can_be_put_back_after_a_reload() {
    let text = "line\n\n".repeat(200);
    let page = open(&text);
    for offset in [100, 200, 300] {
        page.run(&format!("scrollTo(0, {offset})"));
    }
    let told = page.events_within(Duration::from_millis(500));
    assert_eq!(told, [PageEvent::Scrolled(300.0)]);

    page.reload(&markdown_page(&format!("{text}more"), &style(None, &[])));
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
    let width_in = |faces: &'static [CodeFace]| {
        let style = style(Some(FACE_FAMILY), faces);
        let page = OpenPage::load(PAGE, &markdown_page("`0123456789`", &style));
        page.run("await document.fonts.ready; return 'ready'");
        let width =
            page.run("return String(document.querySelector('code').getClientRects()[0].width)");
        width.parse::<f64>().unwrap()
    };

    let (carried, named_alone) = (width_in(&FACES), width_in(&[]));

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

fn no_view_is_made_off_the_main_thread() {
    let is_made = std::thread::spawn(|| PageView::new(PAGE, |_| {}).is_some());
    assert!(!is_made.join().unwrap());
}
