mod code_block;
mod heading_slugs;

use comrak::nodes::{Attributes, Node, NodeHtmlBlock, NodeValue};
use comrak::{Arena, Options, format_html, parse_document};
use multishell_highlight::Highlighter;

use heading_slugs::HeadingSlugs;

/// A Markdown file's HTML as GitHub's parser writes it, raw HTML kept as written; `html::for_page`
/// then filters it.
pub(crate) fn to_html(text: &str) -> String {
    let options = options();
    let arena = Arena::new();
    let document = parse_document(&arena, text, &options);
    rewrite(document);
    let mut html = String::new();
    // Writing to a String never fails.
    let _ = format_html(document, &options, &mut html);
    html
}

fn options() -> Options<'static> {
    let mut options = Options::default();
    options.extension.autolink = true;
    options.extension.footnotes = true;
    options.extension.strikethrough = true;
    options.extension.table = true;
    options.extension.tasklist = true;
    options.render.attributes = true;
    options.render.gfm_quirks = true;
    options.render.tasklist_classes = true;
    options.render.r#unsafe = true;
    options
}

/// In document order, as repeated headings are numbered by it.
fn rewrite<'a>(document: Node<'a>) {
    let mut slugs = HeadingSlugs::default();
    let mut highlighter = Highlighter::new();
    let nodes: Vec<Node<'a>> = document.descendants().collect();
    for node in nodes {
        let text_outside_images =
            matches!(node.data().value, NodeValue::Heading(_)).then(|| text_outside_images(node));
        let mut data = node.data_mut();
        if let Some(text) = text_outside_images {
            let slug = slugs.next_for(&text);
            if !slug.is_empty() {
                let mut attributes = Attributes::default();
                attributes.id = Some(slug);
                data.attrs = Some(Box::new(attributes));
            }
        }
        let replacement = match &data.value {
            NodeValue::CodeBlock(block) => NodeValue::HtmlBlock(NodeHtmlBlock::new(
                code_block::html(&block.literal, &block.info, &mut highlighter),
            )),
            // GitHub writes a newline, which looks the same but keeps find from matching a
            // phrase wrapped in the source.
            NodeValue::SoftBreak => NodeValue::Text(" ".into()),
            _ => continue,
        };
        data.value = replacement;
    }
}

/// What a browser reads as the heading's text, which leaves out an image's alt text.
fn text_outside_images(heading: Node<'_>) -> String {
    let mut text = String::new();
    let mut waiting: Vec<Node<'_>> = vec![heading];
    while let Some(node) = waiting.pop() {
        match &node.data().value {
            NodeValue::Image(_) => continue,
            NodeValue::Text(literal) => text.push_str(literal),
            NodeValue::Code(code) => text.push_str(&code.literal),
            _ => {}
        }
        waiting.extend(node.reverse_children());
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_task_lists_and_strikethrough_render_as_github_renders_them() {
        let html = to_html(
            "| Header | Meaning |\n| --- | --- |\n| `Retry-After` | Seconds |\n\n\
             - [x] done\n- [ ] open\n\n~~gone~~ and https://example.com\n",
        );

        for expected in [
            "<table>",
            "<th>Header</th>",
            "<code>Retry-After</code>",
            "<li class=\"task-list-item\"><input type=\"checkbox\"",
            "checked=\"\" disabled=\"\"",
            "<del>gone</del>",
            "<a href=\"https://example.com\">https://example.com</a>",
        ] {
            assert!(html.contains(expected), "{expected} in {html}");
        }
    }

    #[test]
    fn a_footnote_links_to_its_text_at_the_pages_end_and_back() {
        let html = to_html("One[^note].\n\n[^note]: The text.\n\nTwo.\n");

        assert!(html.contains("<a href=\"#fn-note\" id=\"fnref-note\""));
        assert!(html.find("<p>Two.</p>") < html.find("<li id=\"fn-note\">"));
        assert!(html.contains("href=\"#fnref-note\""));
    }

    #[test]
    fn each_heading_gets_githubs_id_repeats_numbered() {
        let html = to_html("# Rate limits\n\n## Rate limits\n\n## `config` & more!");

        assert!(html.contains("<h1 id=\"rate-limits\">"), "{html}");
        assert!(html.contains("<h2 id=\"rate-limits-1\">"), "{html}");
        assert!(html.contains("<h2 id=\"config--more\">"), "{html}");
    }

    #[test]
    fn a_headings_id_leaves_out_its_images_alt_text_as_githubs_does() {
        let html = to_html("# ![logo *mark*](logo.png) Multishell");

        assert!(html.contains("<h1 id=\"-multishell\">"), "{html}");
    }

    #[test]
    fn a_heading_of_punctuation_alone_carries_no_id() {
        assert_eq!(to_html("# !?"), "<h1>!?</h1>\n");
    }

    #[test]
    fn a_phrase_wrapped_in_the_source_reads_as_one_line() {
        assert_eq!(to_html("one\ntwo"), "<p>one two</p>\n");
    }

    #[test]
    fn a_hard_break_still_breaks_the_line() {
        assert_eq!(to_html("one  \ntwo"), "<p>one<br />\ntwo</p>\n");
    }

    #[test]
    fn braces_after_a_heading_are_text_and_not_attributes() {
        let html = to_html("# Setup {#other .wide}");

        assert!(html.contains("<h1 id=\"setup-other-wide\">Setup {#other .wide}</h1>"));
    }
}
