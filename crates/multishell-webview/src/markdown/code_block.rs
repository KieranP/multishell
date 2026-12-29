use std::ops::Range;

use multishell_highlight::Highlighter;

use crate::html::escaped;
use crate::style::role_class;

/// A code block as a `<pre>`, coloured by the file tabs' highlighter through one class a role,
/// which the page's style colours from the theme.
pub(super) fn html(code: &str, fence_info: &str, highlighter: &mut Highlighter) -> String {
    let code = code.strip_suffix('\n').unwrap_or(code);
    let mut html = String::from("<pre class=\"code\"><code>");
    let mut position = 0;
    let written = |range: Range<usize>| escaped(code.get(range).unwrap_or_default());
    for run in highlighter.code_block_runs(code, fence_info) {
        let Some(class) = role_class(run.role) else {
            continue;
        };
        html.push_str(&written(position..run.range.start));
        html.push_str(&format!("<span class=\"{class}\">"));
        html.push_str(&written(run.range.clone()));
        html.push_str("</span>");
        position = run.range.end;
    }
    html.push_str(&written(position..code.len()));
    html + "</code></pre>\n"
}

#[cfg(test)]
mod tests {
    use crate::markdown::to_html;

    #[test]
    fn a_fenced_block_is_coloured_in_the_language_its_fence_names() {
        let html = to_html("```swift title=a.swift\nlet answer = 42\n```\n");

        assert!(html.contains("<pre class=\"code\"><code>"), "{html}");
        assert!(
            html.contains("<span class=\"hl-keyword\">let</span>"),
            "{html}"
        );
        assert!(
            html.contains("<span class=\"hl-number\">42</span>"),
            "{html}"
        );
        assert!(html.contains("</span></code></pre>"), "{html}");
    }

    #[test]
    fn a_fences_language_ends_at_a_comma_or_brace_as_in_the_source() {
        for fence in ["rust,no_run", "rust{1,3}", "{rust}"] {
            let html = to_html(&format!("```{fence}\nlet answer = 42;\n```\n"));

            assert!(
                html.contains("<span class=\"hl-keyword\">let</span>"),
                "{fence}: {html}"
            );
        }
    }

    #[test]
    fn a_block_in_a_language_with_no_grammar_is_escaped_plain_text() {
        let html = to_html("```nothing\n<b>&</b>\n```\n\n    indented <i>");

        assert!(
            html.contains("<pre class=\"code\"><code>&lt;b&gt;&amp;&lt;/b&gt;</code></pre>"),
            "{html}"
        );
        assert!(html.contains("<code>indented &lt;i&gt;</code>"), "{html}");
    }

    #[test]
    fn a_tag_joined_to_a_prepend_character_in_a_block_is_still_escaped() {
        let html = to_html(
            "```\n\u{600}<link rel=preconnect href=https://10.0.0.1/ x=\n\u{110BD}&amp;\n```",
        );

        assert!(!html.contains("<link"), "{html}");
        assert!(html.contains("\u{600}&lt;link"), "{html}");
        assert!(html.contains("\u{110BD}&amp;amp;"), "{html}");
    }

    #[test]
    fn a_php_block_without_an_opening_tag_is_still_coloured() {
        let html = to_html("```php\nreturn 1;\n```");

        assert!(
            html.contains("<span class=\"hl-keyword\">return</span>"),
            "{html}"
        );
        assert!(!html.contains("?php"), "{html}");
    }
}
