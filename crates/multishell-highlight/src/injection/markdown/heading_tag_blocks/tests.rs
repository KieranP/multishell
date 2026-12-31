use crate::Language::*;
use crate::Role;
use crate::highlighter::probe::{role, role_at_offset, role_in, spans};
use crate::injection::probe::{injections, range_of};

#[test]
fn a_heading_tag_with_text_after_it_on_its_line_is_read_as_an_html_block() {
    let text = "<p>\n</p>\n\n<h1 align=\"center\">Multishell</h1>\n\nText.\n";
    let spans = spans(text, Markdown);
    let prose = range_of(text, "Text.");

    assert_eq!(role_in("h1", text, &spans), Some(Role::Keyword));
    assert_eq!(role_in("align", text, &spans), Some(Role::Attribute));
    assert!(
        spans
            .iter()
            .all(|span| span.range.end <= prose.start || span.range.start >= prose.end)
    );
}

#[test]
fn a_quoted_heading_tag_block_has_its_markers_blanked_and_keeps_their_colour() {
    let text = "> <h2 id=\"a\">Title</h2>\n> <b class=\"x\">more</b>\n";
    let spans = spans(text, Markdown);
    let second_marker = text.find("> <b").expect("the marker is in the text");

    assert_eq!(role_in("class", text, &spans), Some(Role::Attribute));
    assert_eq!(
        role_at_offset(second_marker, &spans),
        Some(Role::Punctuation)
    );
}

#[test]
fn a_heading_tag_line_interrupting_a_paragraph_is_read_as_html_from_that_line() {
    let text = "Intro text\n<h2 align=\"center\">Multishell</h2>\n";
    let found = injections(text, Markdown);
    let tag = text.find("<h2").expect("the tag is in the text");

    assert_eq!(
        found
            .iter()
            .map(|found| found.range.start)
            .collect::<Vec<_>>(),
        [tag]
    );
    assert_eq!(role("align", text, Markdown), Some(Role::Attribute));
}

#[test]
fn a_quoted_heading_tag_line_interrupting_a_paragraph_keeps_its_markers_colour() {
    let text = "> Intro\n> <h2 class=\"x\">T</h2>\n> <b id=\"y\">more</b>\n";
    let spans = spans(text, Markdown);
    let last_marker = text.find("> <b").expect("the marker is in the text");

    assert_eq!(role_in("class", text, &spans), Some(Role::Attribute));
    assert_eq!(role_in("id", text, &spans), Some(Role::Attribute));
    assert_eq!(role_at_offset(last_marker, &spans), Some(Role::Punctuation));
}

#[test]
fn a_quoted_heading_tag_block_blanks_the_marker_of_the_line_after_it() {
    let text = "> <h2 a=\"b\">T</h2>\n> - item\n";
    let found = injections(text, Markdown);

    assert_eq!(
        found
            .iter()
            .map(|found| found.source(text).expect("its range is whole characters"))
            .collect::<Vec<_>>(),
        ["<h2 a=\"b\">T</h2>\n  "]
    );
}

#[test]
fn a_heading_tag_block_left_open_keeps_the_quote_markers_inside_its_colour() {
    let text = "> <h2>T</h2> <!--\n> <div>\n> -->\n";
    let second_marker = text.find("> <div").expect("the marker is in the text");

    assert_eq!(
        role_at_offset(second_marker, &spans(text, Markdown)),
        Some(Role::Punctuation)
    );
}

#[test]
fn a_heading_tag_line_above_a_setext_underline_is_read_as_html() {
    let text = "<h2 a=\"b\">T</h2>\n---\n";

    assert_eq!(role("h2", text, Markdown), Some(Role::Keyword));
}

#[test]
fn a_heading_tag_in_a_fence_stays_the_fences_text_and_one_after_it_is_still_found() {
    let text = "```\n<h2 c=\"d\">U</h2>\n```\n\n<h3 e=\"f\">V</h3>\n";
    let spans = spans(text, Markdown);

    assert_ne!(role_in("c", text, &spans), Some(Role::Attribute));
    assert_eq!(role_in("e", text, &spans), Some(Role::Attribute));
}

#[test]
fn a_heading_tag_opening_a_list_item_is_read_as_an_html_block() {
    let text = "- <h2 class=\"x\">T</h2>\n";

    assert_eq!(role("class", text, Markdown), Some(Role::Attribute));
}

#[test]
fn a_paragraph_not_opening_with_a_heading_tag_stays_markdown() {
    for text in [
        "Use <h1> here.\n",
        "<h7 a>b</h7>\n",
        "<h1x a>b</h1x>\n",
        "a\nThen <h1 b>c</h1>\n",
        "Intro\n    <h1 a=\"b\">T</h1>\n",
        "Intro\n\t<h1 a=\"b\">T</h1>\n",
        "- a\n      <h2 a=\"b\">T</h2>\n",
        "> a\n>\t  <h2 b=\"c\">T</h2>\n",
        "- a\n \t  <h2 b=\"c\">T</h2>\n",
    ] {
        assert!(injections(text, Markdown).is_empty(), "{text:?}");
    }
}

#[test]
fn a_paragraph_mentioning_heading_tags_mid_line_colours_no_tag() {
    let quoted = format!(
        "> start\n{}",
        "> Use <h1> and <h2> here, and <h3> too.\n".repeat(10_000)
    );
    let one_line = format!("x{}\n", " <h1>".repeat(64_000));
    for text in [quoted, one_line] {
        assert!(
            spans(&text, Markdown)
                .iter()
                .all(|span| span.role != Role::Keyword)
        );
    }
}

#[test]
fn a_tab_filling_under_four_columns_past_the_lines_marker_still_opens_a_block() {
    for text in [
        "> Intro\n> \t<h2 a=\"b\">T</h2>\n",
        "- a\n  \t<h2 a=\"b\">T</h2>\n",
        "> \t<h2 a=\"b\">T</h2>\n",
        "- a\n\n  \t<h2 a=\"b\">T</h2>\n",
    ] {
        assert_eq!(role("h2", text, Markdown), Some(Role::Keyword), "{text:?}");
    }
}
