use super::*;
use crate::style::style_with_code_family;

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
        &[],
        move |_, reply| {
            let _ = hold.send(reply);
        },
        || (),
    )
    .unwrap();

    let awaited = wait(page.lay_out(VIEWPORT)).unwrap();
    held.recv().unwrap().answer(None);
    let refused = wait(page.lay_out(VIEWPORT)).unwrap();

    assert!(awaited.size.height > 300);
    assert!(awaited.awaits_images);
    assert!(refused.size.height < 300);
    assert!(!refused.awaits_images);
}

#[test]
fn a_task_lists_box_is_no_taller_than_its_text() {
    let place = Places::markdown("- [x] *done*\n");

    assert!(place.of_element("input").height <= place.of_element("em").height);
}

#[test]
fn a_tables_cells_are_padded_about_their_text_with_one_border_between_them() {
    let place = Places::markdown("word\n\n| <b>a</b> | <i>b</i> |\n|-|-|\n| <s>c</s> | d |\n");

    let text = place.of_element("b");
    let across = place.of_element("i").x - (text.x + text.width);
    let down = place.of_element("td").y - place.of_element("th").y;
    assert!((across - 27.0).abs() < 1.0, "{across}");
    let line = place.of_element("p").height;
    assert!((down - line - 13.0).abs() < 1.0, "{down} {line}");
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

#[test]
fn code_is_drawn_in_a_font_of_the_apps_own_that_is_not_installed() {
    let html = markdown_page(
        &format!("<kbd>{}</kbd>", "m".repeat(100)),
        &style_with_code_family("Own Page Fonts"),
    );
    let width = |fonts| {
        let page = Places::with_fonts(&html, fonts, Box::new(|_| None));
        page.of_element("kbd").width / 100.0
    };

    let own = width(vec![bundled_font_named(*b"Own Page Fonts")]);
    let without = width(Vec::new());

    assert!((own - 0.6 * 14.5).abs() < 0.01, "{own}");
    assert!((own - without).abs() > 0.1, "{own} {without}");
}

fn bundled_font_named(name: [u8; 14]) -> &'static [u8] {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../multishell/resources/fonts/JetBrainsMono-Regular.ttf"
    );
    let wide = |text: &[u8]| -> Vec<u8> { text.iter().flat_map(|byte| [0, *byte]).collect() };
    let (old, new) = (wide(b"JetBrains Mono"), wide(&name));
    let mut font = std::fs::read(file).unwrap();
    for start in 0..font.len() - old.len() {
        if font[start..].starts_with(&old) {
            font[start..start + new.len()].copy_from_slice(&new);
        }
    }
    font.leak()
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
