use super::*;

#[test]
fn a_closed_details_shows_its_summary_alone_and_an_open_one_its_text() {
    let height = |html: &str| TestPage::markdown(html).lay_out(VIEWPORT).height;
    let body = "bare<summary>s</summary><br>text";

    let closed = height(&format!("<details>{body}</details>"));
    let open = height(&format!("<details open>{body}</details>"));

    assert_eq!(closed, height("<details><summary>s</summary></details>"));
    assert!(open > closed + 40, "{open} {closed}");
}

#[test]
fn a_details_with_no_summary_is_headed_as_a_browser_heads_it() {
    let page = text_of(markdown_page(
        "<details>hidden</details>",
        &plain_style(true),
    ));

    assert_eq!(page.trim(), "Detailshidden");
}

#[test]
fn an_image_that_does_not_come_is_drawn_as_its_alt_text() {
    for source in [
        "a.png",
        "http://img.example/a.png",
        "data:image/png;base64,AAAA",
        "",
    ] {
        let html = format!("<img src=\"{source}\" alt=\"The logo\" width=\"50\">");

        assert_eq!(
            text_of(markdown_page(&html, &plain_style(true))).trim(),
            "The logo",
            "{source}"
        );
    }
}

#[test]
fn an_image_keeps_its_place_until_it_is_known_not_to_come() {
    let (hold, held) = mpsc::channel();
    let page = DrawnPage::open(
        markdown_page(
            "<img src=\"a.png\" alt=\"A\" height=\"300\">",
            &plain_style(true),
        ),
        "README.md",
        move |_, reply| {
            let _ = hold.send(reply);
        },
        || (),
    )
    .unwrap();

    let awaited = wait(page.lay_out(VIEWPORT)).unwrap();
    held.recv().unwrap().answer(None);
    let refused = wait(page.lay_out(VIEWPORT)).unwrap();

    assert!(awaited.height > 300);
    assert!(refused.height < 300);
}

#[test]
fn a_task_lists_box_is_no_taller_than_its_text() {
    let place = Places::markdown("- [x] *done*\n");

    assert!(place.of_element("input").height <= place.of_element("em").height);
}

#[test]
fn inline_code_is_padded_at_its_ends_without_text_of_its_own() {
    let place = Places::markdown("<b>a</b>`code`<i>b</i>");

    let before = place.of_element("b");
    let after = place.of_element("i");
    let code = after.x - (before.x + before.width);
    let bare = Places::markdown(
        "<b>a</b><samp style=\"font:12.5px 'Multishell System Code',monospace\">code</samp><i>b</i>",
    );
    let start = bare.of_element("b");
    let bare = bare.of_element("i").x - (start.x + start.width);
    assert!((code - bare - 10.0).abs() < 1.5, "{code} {bare}");
    assert_eq!(
        text_of(markdown_page("a `code` b", &plain_style(true))).trim(),
        "a code b"
    );
}

#[test]
fn text_and_code_are_drawn_upright_and_only_emphasis_slanted() {
    for bar in ["|", "`|`"] {
        assert!(has_upright_stem(bar), "{bar}");
        let emphasised = format!("*{bar}*");
        assert!(!has_upright_stem(&emphasised), "{emphasised}");
    }
}

fn has_upright_stem(markdown: &str) -> bool {
    let page = TestPage::markdown(markdown);
    let PageSize { width, height } = page.lay_out(PageViewport {
        scale: 4.0,
        ..VIEWPORT
    });
    let drawn = page.paint(PageArea {
        left: 0,
        top: 0,
        width,
        height,
    });
    let text_color = [6, 6, 6, 255];
    let rows_of_text = |left| {
        (0..height)
            .filter(|top| drawn.at(left, *top) == text_color)
            .count()
    };
    (0..width).any(|left| rows_of_text(left) > 40)
}
