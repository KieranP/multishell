//! Links in a pane's text: where a line holds one, the cells it covers, and
//! which a click may open. Docs/design/terminals/links.md says why.

use std::ops::Range;
use std::sync::{Arc, LazyLock};

use libghostty_vt::style::Underline;
use regex::Regex;
use url::Url;

use super::frame::Frame;

/// Where a link leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LinkTarget {
    /// The text itself, as the pane shows it.
    Printed(String),
    /// What an OSC 8 sequence named, which the pane shows nowhere.
    Hyperlink(String),
}

/// A cell of the rows in view, from their top left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinkCell {
    pub(crate) column: u16,
    pub(crate) row: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PaneLink {
    pub(crate) target: LinkTarget,
    /// Those in view; a wrapped link can start or end out of it.
    pub(crate) cells: Vec<LinkCell>,
}

/// The scheme branch of Ghostty's `url.zig`, whose last look-behind is
/// `without_trailing_punctuation`, as this crate has none.
static SCHEME_LINK: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(https?://|mailto:|ftp://|file:|ssh:|git://|ssh://|tel:|magnet:|ipfs://|ipns://|gemini://|gopher://|news:)",
        r"(?:\[[:0-9a-fA-F]+\](?::[0-9]+)?|[\w\-.~:/?#@!$&*+,;=%]+(?:[\(\[]\w*[\)\]])?)+",
    ))
    .ok()
});

/// Controls, bidirectional overrides and what draws nothing, which could make
/// a link read as one target while naming another.
static DISGUISING_CHARACTER: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        r"[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\p{Variation_Selector}",
        r"\u{034F}\u{115F}\u{1160}\u{3164}\u{FFA0}]",
    ))
    .ok()
});

/// The bytes of the link in `line` that covers byte `at`.
pub(crate) fn link_range(line: &str, at: usize) -> Option<Range<usize>> {
    let pattern = SCHEME_LINK.as_ref()?;
    pattern.captures_iter(line).find_map(|found| {
        let (whole, scheme) = (found.get(0)?, found.get(1)?);
        let end = whole.start() + whole.as_str().trim_end_matches([',', '.']).len();
        let range = whole.start()..end;
        (end > scheme.end() && range.contains(&at)).then_some(range)
    })
}

/// What the browser or mail app may be handed for a click, `None` for any
/// other link. A program in the pane wrote it, so the schemes are a short list.
pub(crate) fn web_or_mail_url(target: &LinkTarget) -> Option<Url> {
    let LinkTarget::Printed(text) = target else {
        return None;
    };
    if DISGUISING_CHARACTER.as_ref()?.is_match(text) {
        return None;
    }
    let url = Url::parse(text).ok()?;
    let is_allowed = match url.scheme() {
        // Parsing reads `https:name` as a host, where the text shows none.
        "http" | "https" => text[url.scheme().len()..].starts_with("://"),
        "mailto" => has_recipient(&url),
        _ => false,
    };
    is_allowed.then_some(url)
}

/// An address in the path, or a `to` in the query, which mail apps fill in from.
fn has_recipient(url: &Url) -> bool {
    let is_addressed_in_query = || {
        url.query_pairs()
            .any(|(name, value)| name.eq_ignore_ascii_case("to") && !value.is_empty())
    };
    !url.path().is_empty() || is_addressed_in_query()
}

/// As Ghostty marks a hovered link: text underlined already gets a second line.
pub(crate) fn underline(frame: &mut Frame, cells: &[LinkCell]) {
    for place in cells {
        let cell = frame
            .rows
            .get_mut(usize::from(place.row))
            .and_then(|row| Arc::make_mut(row).cells.get_mut(usize::from(place.column)));
        if let Some(cell) = cell {
            cell.underline = match cell.underline {
                Underline::Single => Underline::Double,
                _ => Underline::Single,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links_in(line: &str) -> Vec<&str> {
        let mut found: Vec<&str> = Vec::new();
        for (at, _) in line.char_indices() {
            if let Some(range) = link_range(line, at)
                && found.last() != Some(&&line[range.clone()])
            {
                found.push(&line[range]);
            }
        }
        found
    }

    #[test]
    fn ghosttys_own_cases_for_links_with_a_scheme_find_the_same_text() {
        let cases = [
            ("hello https://example.com world", "https://example.com"),
            (
                "https://example.com/foo(bar) more",
                "https://example.com/foo(bar)",
            ),
            (
                "https://example.com/foo(bar)baz more",
                "https://example.com/foo(bar)baz",
            ),
            (
                "Link inside (https://example.com) parens",
                "https://example.com",
            ),
            (
                "Link period https://example.com. More text.",
                "https://example.com",
            ),
            (
                "Link trailing comma https://example.com, more text.",
                "https://example.com",
            ),
            (
                "Link in double quotes \"https://example.com\" and more",
                "https://example.com",
            ),
            (
                "Link in single quotes 'https://example.com' and more",
                "https://example.com",
            ),
            (
                "also match http://example.com non-secure links",
                "http://example.com",
            ),
            (
                "match tel://+12123456789 phone numbers",
                "tel://+12123456789",
            ),
            (
                "match with query url https://example.com?query=1&other=2 and more text.",
                "https://example.com?query=1&other=2",
            ),
            (
                "[mode 2027](https://github.com/contour-terminal/terminal-unicode-core) for",
                "https://github.com/contour-terminal/terminal-unicode-core",
            ),
            ("dot.http://example.com", "http://example.com"),
            (
                "weird characters https://example.com/~user/?query=1&other=2#hash and more",
                "https://example.com/~user/?query=1&other=2#hash",
            ),
            (
                "square brackets https://example.com/[foo] and more",
                "https://example.com/[foo]",
            ),
            (
                "statements [https://example.com/docs/Too-Many-Statements.md]",
                "https://example.com/docs/Too-Many-Statements.md",
            ),
            ("match ftp://example.com ftp links", "ftp://example.com"),
            ("match file://example.com file links", "file://example.com"),
            ("match ssh://example.com ssh links", "ssh://example.com"),
            ("match git://example.com git links", "git://example.com"),
            ("match tel:+18005551234 tel links", "tel:+18005551234"),
            (
                "match magnet:?xt=urn:btih:1234567890 magnet links",
                "magnet:?xt=urn:btih:1234567890",
            ),
            (
                "match ipfs://QmSomeHashValue ipfs links",
                "ipfs://QmSomeHashValue",
            ),
            (
                "match ipns://QmSomeHashValue ipns links",
                "ipns://QmSomeHashValue",
            ),
            (
                "match gemini://example.com gemini links",
                "gemini://example.com",
            ),
            (
                "match gopher://example.com gopher links",
                "gopher://example.com",
            ),
            (
                "match news:comp.infosystems.www.servers.unix news links",
                "news:comp.infosystems.www.servers.unix",
            ),
            (
                "Serving HTTP on :: port 8000 (http://[::]:8000/)",
                "http://[::]:8000/",
            ),
            (
                "IPv6 address https://[2001:db8::1]:8080/path",
                "https://[2001:db8::1]:8080/path",
            ),
            ("IPv6 localhost http://[::1]:3000", "http://[::1]:3000"),
            (
                "IPv6 with query https://[2001:db8::1]:8080/api?param=value&other=123",
                "https://[2001:db8::1]:8080/api?param=value&other=123",
            ),
            (
                "IPv6 multiple zeros http://[2001:0:0:0:0:0:0:1]",
                "http://[2001:0:0:0:0:0:0:1]",
            ),
            (
                "IPv6 in markdown [link](http://[2001:db8::1]/docs)",
                "http://[2001:db8::1]/docs",
            ),
        ];
        for (line, expected) in cases {
            assert_eq!(links_in(line), [expected], "{line}");
        }
    }

    #[test]
    fn the_link_found_is_the_one_under_the_pointer() {
        let line = "links https://yahoo.com mailto:test@example.com ssh://1.2.3.4";
        assert_eq!(
            links_in(line),
            [
                "https://yahoo.com",
                "mailto:test@example.com",
                "ssh://1.2.3.4"
            ]
        );
        assert_eq!(link_range(line, 0), None);
    }

    #[test]
    fn a_scheme_with_nothing_but_full_stops_after_it_is_no_link() {
        assert!(links_in("see https://... for more").is_empty());
        assert!(links_in("mailto: nobody").is_empty());
    }

    fn opened(text: &str) -> Option<String> {
        web_or_mail_url(&LinkTarget::Printed(text.to_owned())).map(String::from)
    }

    #[test]
    fn a_web_link_opens_only_with_a_host() {
        assert_eq!(
            opened("https://example.com/a?b=1").as_deref(),
            Some("https://example.com/a?b=1")
        );
        assert_eq!(
            opened("HTTP://example.com").as_deref(),
            Some("http://example.com/")
        );
        assert_eq!(opened("https:relative"), None);
        assert_eq!(opened("https://"), None);
        assert_eq!(opened("https://?a=b"), None);
    }

    #[test]
    fn a_mail_link_opens_only_with_an_address() {
        assert_eq!(
            opened("mailto:a@example.com").as_deref(),
            Some("mailto:a@example.com")
        );
        assert_eq!(
            opened("mailto:?to=a@example.com&subject=x").as_deref(),
            Some("mailto:?to=a@example.com&subject=x")
        );
        assert_eq!(opened("mailto:"), None);
        assert_eq!(opened("mailto:?subject=x"), None);
        assert_eq!(opened("mailto:?to="), None);
    }

    #[test]
    fn another_scheme_is_refused() {
        for text in [
            "vscode://file/tmp/x",
            "ssh://example.com",
            "x-apple.systempreferences:com.apple.preference",
            "javascript:alert(1)",
            "file:///System/Applications/Calculator.app",
            "",
        ] {
            assert_eq!(opened(text), None, "{text}");
        }
    }

    #[test]
    fn a_link_with_a_character_that_can_disguise_it_is_refused() {
        for character in [
            '\u{202E}',
            '\n',
            '\u{200B}',
            '\u{200D}',
            '\u{00AD}',
            '\u{2028}',
            '\u{FE0F}',
            '\u{3164}',
            '\u{034F}',
            '\u{E0041}',
        ] {
            let text = format!("https://exa{character}mple.com");
            assert_eq!(opened(&text), None, "{}", text.escape_unicode());
        }
    }

    #[test]
    fn a_hyperlink_whose_target_the_pane_never_shows_opens_no_web_page_or_mail() {
        for target in ["https://example.com", "mailto:a@example.com"] {
            let hyperlink = LinkTarget::Hyperlink(target.to_owned());
            assert_eq!(web_or_mail_url(&hyperlink), None, "{target}");
        }
    }
}
