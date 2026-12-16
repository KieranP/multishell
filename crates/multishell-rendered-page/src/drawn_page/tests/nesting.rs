use super::*;

const DEEP: usize = 3_000;

fn draws(html: String) -> PagePixels {
    let page = TestPage::without_images(html);
    page.lay_out(VIEWPORT);
    page.paint(PageArea {
        left: 0,
        top: 0,
        width: 800,
        height: 600,
    })
}

fn page_of(body: &str) -> String {
    markdown_page(body, &plain_style(true))
}

#[test]
fn elements_nested_without_end_are_drawn() {
    for tag in ["div", "span", "details open", "blockquote", "ul><li"] {
        draws(page_of(&format!(
            "<div>{}a",
            format!("<{tag}>").repeat(DEEP)
        )));
    }
}

#[test]
fn tables_nested_without_end_are_drawn() {
    draws(page_of(&format!(
        "<div>{}a",
        "<table><tr><td>".repeat(2_000)
    )));
}

#[test]
fn formatting_closed_out_of_order_cannot_nest_a_page_past_its_limit() {
    let depth = 2_000;
    let html = format!("<div>{}<div>a{}", "<b>".repeat(depth), "</b>".repeat(depth));

    draws(page_of(&html));
}

#[test]
fn markdown_quotes_nested_without_end_are_drawn() {
    draws(page_of(&format!("{}a", ">".repeat(DEEP))));
}

#[test]
fn what_is_nested_past_the_limit_keeps_its_order() {
    let html = format!("<div>{}<u>a<i>b</i>c</u>d<s>e</s>", "<div>".repeat(600));

    assert_eq!(text_of(page_of(&html)).trim(), "abcde");
}

#[test]
fn an_svg_nested_without_end_is_left_out_or_drawn() {
    let nested = |depth: usize| {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\">{}\
             <rect width=\"10\" height=\"10\" fill=\"#f00\"/>{}</svg>",
            "<g opacity=\"0.99\">".repeat(depth),
            "</g>".repeat(depth)
        )
    };
    for depth in [900, 10_000] {
        draws(svg_page(&nested(depth), &plain_style(true)));
        draws(page_of(&nested(depth)));
    }
}

#[test]
fn a_style_nested_without_end_is_drawn() {
    for (open, close) in [("calc(", ")"), ("(", ")"), ("max(1px,", ")"), ("[", "]")] {
        let value = format!("{}1px{}", open.repeat(DEEP), close.repeat(DEEP));
        draws(page_of(&format!("<p style=\"width:{value}\">a</p>")));
        draws(page_of(&format!("<p style=\"width:calc({value})\">a</p>")));
    }
}

#[test]
fn every_kind_of_box_nested_to_the_limit_is_drawn() {
    for style in [
        "display:flex",
        "display:grid",
        "display:inline-block",
        "float:left",
        "opacity:0.99;overflow:hidden;border-radius:4px",
        "position:absolute",
        "transform:rotate(1deg)",
    ] {
        let open = format!("<div style=\"{style}\">").repeat(500);
        draws(page_of(&format!("<div>{open}a")));
    }
}
