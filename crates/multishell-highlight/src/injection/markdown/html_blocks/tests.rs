use crate::Language::*;
use crate::highlighter::probe::{role, role_at_offset, role_in, role_of_last, spans};
use crate::injection::probe::{injections, injections_within, range_of};
use crate::{Highlighter, Role};

#[test]
fn an_html_block_is_highlighted_as_html() {
    let text = "# Title\n\n<section align=\"center\">\n  Hello\n</section>\n\nText.\n";
    let spans = spans(text, Markdown);

    assert_eq!(role_in("section", text, &spans), Some(Role::Keyword));
    assert_eq!(role_in("align", text, &spans), Some(Role::Attribute));
    assert_eq!(role_in("center", text, &spans), Some(Role::String));
}

#[test]
fn a_comment_block_is_highlighted_as_an_html_comment() {
    let text = "<!-- prettier-ignore -->\n\nText.\n";

    assert_eq!(role("prettier-ignore", text, Markdown), Some(Role::Comment));
}

#[test]
fn an_html_block_ends_at_a_blank_line_leaving_the_heading_after_it_markdown() {
    let text = "<div>\n<b>a</b>\n</div>\n\n## Next\n";
    let found = injections(text, Markdown);
    let heading = text.find("## Next").expect("the heading is in the text");

    assert_eq!(
        found
            .iter()
            .map(|found| (found.language, found.range.start))
            .collect::<Vec<_>>(),
        [(Html, 0)]
    );
    assert!(found.iter().all(|found| found.range.end <= heading));
}

#[test]
fn an_html_block_in_a_quote_has_its_markers_blanked_and_keeps_their_colour() {
    let text = "> <div\n> class=\"a\">\n> </div>\n";
    let spans = spans(text, Markdown);
    let found = injections(text, Markdown);
    let second_marker = text.find("> class").expect("the marker is in the text");

    assert_eq!(
        found
            .iter()
            .map(|found| found.source(text).expect("its range is whole characters"))
            .collect::<Vec<_>>(),
        ["<div\n  class=\"a\">\n  </div>\n"]
    );
    assert_eq!(role_in("class", text, &spans), Some(Role::Attribute));
    assert_eq!(
        role_at_offset(second_marker, &spans),
        Some(Role::Punctuation)
    );
}

#[test]
fn an_html_block_ending_the_file_with_no_newline_stays_within_the_text() {
    let text = "Text.\n\n<div>a</div>";
    let found = injections(text, Markdown);

    assert_eq!(
        found
            .iter()
            .map(|found| found.range.end)
            .collect::<Vec<_>>(),
        [text.len()]
    );
    assert_eq!(role("div", text, Markdown), Some(Role::Keyword));
}

#[test]
fn a_closing_tag_in_a_later_block_closes_the_element_an_earlier_one_opened() {
    let text = "<details>\n<summary>Hi</summary>\n\nBody **text**\n\n</details>\n";

    assert_eq!(
        role_of_last("details", text, &spans(text, Markdown)),
        Some(Role::Keyword)
    );
}

#[test]
fn markdown_between_html_blocks_keeps_its_own_colours() {
    let text = "<details>\n\n- item\n\n```swift\nlet a = 1\n```\n\n</details>\n";
    let spans = spans(text, Markdown);

    assert_eq!(role_in("-", text, &spans), Some(Role::Punctuation));
    assert_eq!(role_in("let", text, &spans), Some(Role::Keyword));
}

#[test]
fn a_string_left_open_in_one_block_colours_no_markdown_before_the_next() {
    let text = "<p title=\"a\n\nProse\n\n<p title=\"b\">\n";
    let prose = range_of(text, "Prose");

    assert!(
        spans(text, Markdown)
            .iter()
            .all(|span| span.range.end <= prose.start || span.range.start >= prose.end)
    );
}

#[test]
fn a_closing_tag_in_a_kept_range_is_read_with_the_block_that_opened_it_above() {
    let text = "<table>\n<tr>\n\n**a**\n\n</tr>\n</table>\n";
    let closing = range_of(text, "</table>");

    let spans = Highlighter::new().highlight_within(text, Markdown, &[closing]);

    assert_eq!(role_of_last("table", text, &spans), Some(Role::Keyword));
}

#[test]
fn a_kept_range_only_in_the_markdown_between_blocks_finds_no_html() {
    let text = "<p>\n</p>\n\nProse row\n\n<div>\n</div>\n";

    assert!(injections_within(text, Markdown, Some(&[range_of(text, "Prose row")])).is_empty());
}

#[test]
fn a_cdata_or_processing_instruction_block_keeps_markdowns_colour() {
    for text in ["<![CDATA[\nx < y\n]]>\n", "<?php echo 1; ?>\n"] {
        assert!(injections(text, Markdown).is_empty(), "{text:?}");
    }
}

#[test]
fn a_script_in_an_html_block_is_highlighted_in_its_language() {
    let text = "<script>\nconst a = 1\n</script>\n";

    assert_eq!(role("const", text, Markdown), Some(Role::Keyword));
}
