mod addresses;
pub(crate) mod for_browser;
mod tag_filter;
mod tags;

use tags::Markup;

/// A rendered body made ready for its page: the tags GitHub filters escaped, and every address
/// read as GitHub reads it.
pub(crate) fn for_page(body: &str) -> String {
    let body = tag_filter::escaping_filtered(body);
    let mut html = String::with_capacity(body.len());
    for markup in tags::split(&body) {
        match markup {
            Markup::OpeningTag(tag) => html.push_str(&addresses::rewritten(&tag)),
            Markup::Other(text) => html.push_str(text),
        }
    }
    html
}

/// Safe as element text and as a quoted attribute's value.
pub(crate) fn escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(character),
        }
    }
    escaped
}

/// An attribute's value as a browser reads it, for the references an address is written with. A
/// name not known here stays as written, which names a file no worktree has.
fn unescaped(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(start) = rest.find('&') {
        text.push_str(&rest[..start]);
        rest = &rest[start..];
        let reference = rest.split_once(';').and_then(|(name, after)| {
            let character = match &name[1..] {
                "amp" => '&',
                "apos" => '\'',
                "gt" => '>',
                "lt" => '<',
                "quot" => '"',
                name => numbered(name.strip_prefix('#')?)?,
            };
            Some((character, after))
        });
        let (character, after) = reference.unwrap_or(('&', &rest[1..]));
        text.push(character);
        rest = after;
    }
    text + rest
}

fn numbered(number: &str) -> Option<char> {
    let code = match number.strip_prefix(['x', 'X']) {
        Some(digits) => u32::from_str_radix(digits, 16),
        None => number.parse(),
    };
    char::from_u32(code.ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::to_html;

    fn page(markdown: &str) -> String {
        for_page(&to_html(markdown))
    }

    #[test]
    fn raw_html_is_kept_but_the_tags_github_filters_are_escaped() {
        let html = page(
            "<p align=\"center\"><img src=\"logo.png\" alt=\"Logo\"></p>\n\n\
             <script>alert(1)</script>\n",
        );

        assert!(html.contains("<p align=\"center\"><img src=\"logo.png\" alt=\"Logo\"></p>"));
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script>"));
    }

    #[test]
    fn link_meta_and_base_tags_are_escaped_as_githubs_sanitizer_drops_them() {
        let html = page(
            "<link rel=\"preconnect\" href=\"https://tracker.example\">\n\n\
             Text <meta http-equiv=\"refresh\" content=\"0; url=https://x.example\"> \
             and <BASE href=\"/\">\n",
        );

        for tag in ["<link", "<meta", "<BASE"] {
            assert!(!html.contains(tag), "{tag} in {html}");
        }
        assert!(html.contains("&lt;link rel=\"preconnect\""));
    }

    #[test]
    fn a_remote_image_is_named_apart_and_a_local_one_resolves_in_the_worktree() {
        let html = page(
            "[![Build status](https://ci.example.com/badge.svg)](https://ci.example.com) \
             ![Diagram](docs/flow.png)\n\n\
             <img src='https://a.example/light.png'>\n",
        );

        for expected in [
            "<a href=\"https://ci.example.com\">\
             <img src=\"multishell-remote://ci.example.com/badge.svg\" alt=\"Build status\" /></a>",
            "<img src=\"docs/flow.png\" alt=\"Diagram\" />",
            "<img src='multishell-remote://a.example/light.png'>",
        ] {
            assert!(html.contains(expected), "{expected} in {html}");
        }
    }

    #[test]
    fn an_address_without_a_scheme_but_a_host_is_read_over_https_as_on_github() {
        let html = page(
            "![Logo](//cdn.example.com/logo.png) [docs](//example.com/docs)\n\
             <img src=\"//cdn.example.com/badge.svg\"> <a HREF='//example.com/b'>b</a>\n\n\
             <p align=\"center\"><img width=\"80\" src = //cdn.example.com/c.png></p>\n",
        );

        for expected in [
            "<img src=\"multishell-remote://cdn.example.com/logo.png\" alt=\"Logo\" />",
            "<a href=\"https://example.com/docs\">docs</a>",
            "<img src=\"multishell-remote://cdn.example.com/badge.svg\">",
            "<a HREF='https://example.com/b'>b</a>",
            "<img width=\"80\" src = multishell-remote://cdn.example.com/c.png>",
        ] {
            assert!(html.contains(expected), "{expected} in {html}");
        }
        assert!(!html.contains("\"//"));
    }

    #[test]
    fn a_value_is_read_with_its_character_references_and_a_bare_ampersand_kept() {
        for (written, read) in [
            ("a?b=1&amp;c=2", "a?b=1&c=2"),
            ("&lt;&gt;&quot;&apos;&#39;&#x1F600;", "<>\"''\u{1F600}"),
            ("a&b=1&", "a&b=1&"),
            ("a&b;c&amp;d", "a&b;c&d"),
            ("&#xD800;&#;&;", "&#xD800;&#;&;"),
        ] {
            assert_eq!(unescaped(written), read, "{written}");
        }
    }

    #[test]
    fn each_candidate_of_a_srcset_is_named_as_an_image_is_and_keeps_its_descriptor() {
        let html = "<picture><source media=\"(prefers-color-scheme: dark)\" \
                    srcset=\"https://h/dark.png, //h/dark@2x.png 2x,dark@3x.png 3x\">\
                    <img srcset='https://h/a.png 100w' src=\"a.png\"></picture>";

        assert_eq!(
            for_page(html),
            "<picture><source media=\"(prefers-color-scheme: dark)\" \
             srcset=\"multishell-remote://h/dark.png, multishell-remote://h/dark@2x.png 2x,\
             dark@3x.png 3x\">\
             <img srcset='multishell-remote://h/a.png 100w' src=\"a.png\"></picture>"
        );
    }
}
