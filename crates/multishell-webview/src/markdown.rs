mod code_block;
mod heading_slugs;

use comrak::nodes::{Attributes, Node, NodeHtmlBlock, NodeValue};
use comrak::{Arena, Options, format_html, parse_document};
use multishell_highlight::Highlighter;

use heading_slugs::HeadingSlugs;

/// A Markdown file's HTML as GitHub's parser writes it, raw HTML kept as written; `html::for_page`
/// then filters it.
pub(crate) fn to_html(text: &str) -> String {
    let options = options(text);
    let arena = Arena::new();
    let mut document = parse_document(&arena, text, &options);
    let titled_alerts = titled_alert_lines(document);
    if !titled_alerts.is_empty() {
        let text = with_alert_markers_hidden(text, &titled_alerts);
        document = parse_document(&arena, &text, &options);
    }
    rewrite(document);
    let mut html = String::new();
    // Writing to a String never fails.
    let _ = format_html(document, &options, &mut html);
    html
}

/// Counted from 1. comrak takes words beside an alert's marker as a title of plain text, where
/// GitHub leaves the whole a quote.
fn titled_alert_lines(document: Node<'_>) -> Vec<usize> {
    document
        .descendants()
        .filter_map(|node| {
            let data = node.data();
            match &data.value {
                NodeValue::Alert(alert) if alert.title.is_some() => Some(data.sourcepos.start.line),
                _ => None,
            }
        })
        .collect()
}

/// `text` with a backslash in the marker each of `lines` holds, which is not drawn and keeps
/// comrak from reading an alert. `lines` rise.
fn with_alert_markers_hidden(text: &str, lines: &[usize]) -> String {
    let starts = line_starts(text);
    let mut hidden = String::with_capacity(text.len() + lines.len());
    let mut copied = 0;
    for line in lines {
        let Some(start) = line.checked_sub(1).and_then(|index| starts.get(index)) else {
            continue;
        };
        let Some(marker) = text[*start..].find("[!") else {
            continue;
        };
        let after_bracket = start + marker + 1;
        hidden.push_str(&text[copied..after_bracket]);
        hidden.push('\\');
        copied = after_bracket;
    }
    hidden.push_str(&text[copied..]);
    hidden
}

/// A lone carriage return ends a line in CommonMark too.
fn line_starts(text: &str) -> Vec<usize> {
    let bytes = text.as_bytes();
    let after_each_line = bytes.iter().enumerate().filter_map(|(index, byte)| {
        let ends_line = match byte {
            b'\n' => true,
            b'\r' => bytes.get(index + 1) != Some(&b'\n'),
            _ => false,
        };
        ends_line.then_some(index + 1)
    });
    std::iter::once(0).chain(after_each_line).collect()
}

const FRONT_MATTER_DELIMITER: &str = "---";

/// A blank line under the opening `---` makes it a rule, as Pandoc reads it; comrak would take
/// everything down to the next rule.
fn may_open_with_front_matter(text: &str) -> bool {
    text.lines()
        .nth(1)
        .is_some_and(|line| !line.trim().is_empty())
}

/// The YAML between the two delimiter lines.
fn front_matter_body(front_matter: &str) -> &str {
    let lines = front_matter.trim_end();
    let lines = lines.strip_prefix(FRONT_MATTER_DELIMITER).unwrap_or(lines);
    let lines = lines.strip_suffix(FRONT_MATTER_DELIMITER).unwrap_or(lines);
    lines
        .trim_start_matches([' ', '\t'])
        .trim_start_matches(['\r', '\n'])
        .trim_end()
}

fn options(text: &str) -> Options<'static> {
    let mut options = Options::default();
    if may_open_with_front_matter(text) {
        options.extension.front_matter_delimiter = Some(FRONT_MATTER_DELIMITER.to_owned());
    }
    options.extension.alerts = true;
    options.extension.autolink = true;
    options.extension.footnotes = true;
    options.extension.strikethrough = true;
    options.extension.table = true;
    options.extension.tasklist = true;
    options.render.attributes = true;
    options.render.gfm_quirks = true;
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
            NodeValue::FrontMatter(front_matter) => {
                let body = front_matter_body(front_matter);
                if body.is_empty() {
                    continue;
                }
                NodeValue::HtmlBlock(NodeHtmlBlock::new(code_block::html(
                    body,
                    "yaml",
                    &mut highlighter,
                )))
            }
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
            "<li><input type=\"checkbox\"",
            "checked=\"\" disabled=\"\"",
            "<del>gone</del>",
            "<a href=\"https://example.com\">https://example.com</a>",
        ] {
            assert!(html.contains(expected), "{expected} in {html}");
        }
    }

    #[test]
    fn a_quote_opening_with_githubs_marker_is_an_alert_named_for_its_kind() {
        for (marker, kind, title) in [
            ("[!NOTE]", "note", "Note"),
            ("[!tip]", "tip", "Tip"),
            ("[!IMPORTANT]", "important", "Important"),
            ("[!WARNING]", "warning", "Warning"),
            ("[!CAUTION]", "caution", "Caution"),
        ] {
            assert_eq!(
                to_html(&format!("> {marker}\n> Mind the *gap*.\n")),
                format!(
                    "<div class=\"markdown-alert markdown-alert-{kind}\">\n\
                     <p class=\"markdown-alert-title\">{title}</p>\n\
                     <p>Mind the <em>gap</em>.</p>\n</div>\n"
                )
            );
        }
        assert!(to_html("> [!OTHER]\n> Text\n").starts_with("<blockquote>"));
    }

    #[test]
    fn words_beside_an_alerts_marker_leave_it_a_quote_with_its_links_and_marks() {
        for (text, html) in [
            (
                "> [!NOTE] See the [guide](guide.md)\n> and **more**\n",
                "<p>[!NOTE] See the <a href=\"guide.md\">guide</a> and <strong>more</strong></p>",
            ),
            (
                "> [!NOTE](https://x.example)\n",
                "<p><a href=\"https://x.example\">!NOTE</a></p>",
            ),
        ] {
            assert_eq!(
                to_html(text),
                format!("<blockquote>\n{html}\n</blockquote>\n")
            );
        }
    }

    #[test]
    fn each_alert_is_judged_by_its_own_line_whatever_ends_the_lines_above() {
        let text = "---\r\nname: a\r\n---\r\n\rIntro [!TIP] é\r\r\n\
                    - > [!TIP] Words\n\n> [!TIP]\n> Body\n";

        let html = to_html(text);

        assert!(html.contains("<blockquote>\n<p>[!TIP] Words</p>"), "{html}");
        assert!(html.contains("<p>Intro [!TIP] é</p>"), "{html}");
        assert_eq!(html.matches("markdown-alert-title").count(), 1, "{html}");
    }

    #[test]
    fn front_matter_is_a_yaml_block_and_not_a_heading() {
        for text in [
            "---\nname: review\n---\n\n# Review\n",
            "---\r\nname: review\r\n--- \r\n# Review\r\n",
        ] {
            let html = to_html(text);

            let (block, rest) = html.split_once("</pre>").unwrap();
            assert!(block.starts_with("<pre class=\"code\"><code>"), "{html}");
            assert!(block.contains("name") && block.contains("hl-"), "{html}");
            assert!(!block.contains("---"), "{html}");
            assert_eq!(rest.trim(), "<h1 id=\"review\">Review</h1>");
        }
    }

    #[test]
    fn front_matter_holding_nothing_draws_nothing() {
        assert_eq!(to_html("---\n---\n\nText\n"), "<p>Text</p>\n");
    }

    #[test]
    fn a_rule_opening_a_file_is_still_a_rule() {
        let html = to_html("---\n\nFirst\n\n---\n\nSecond\n");

        let expected = "<hr />\n<p>First</p>\n<hr />\n<p>Second</p>\n";
        assert_eq!(html, expected);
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
