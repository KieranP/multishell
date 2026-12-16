//! Links in a pane's text: where a line holds one, the cells it covers, and
//! which a click may open. Docs/design/terminals/links.md says why.

use std::ops::Range;
use std::sync::{Arc, LazyLock};

use libghostty_vt::style::Underline;
use multishell_daemon::names_a_kind_links_open;
use multishell_highlight::Language;
use regex::Regex;
use url::Url;

use super::frame::Frame;
use super::path_links::PathFinder;

/// Where a link leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LinkTarget {
    /// The text itself, as the pane shows it.
    Printed(String),
    /// What an OSC 8 sequence named, which the pane shows nowhere.
    Hyperlink(String),
    /// A file's bare name, its line and column after it: `main.rs:12`, which
    /// as text alone would read as a URL with a scheme.
    FileName(String),
}

impl LinkTarget {
    pub(crate) fn text(&self) -> &str {
        let (Self::Printed(text) | Self::Hyperlink(text) | Self::FileName(text)) = self;
        text
    }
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

/// The bytes of the link in `line` that covers byte `at`: as in Ghostty, the
/// leftmost match is taken and the next looked for past it.
pub(crate) fn link_range(line: &str, at: usize) -> Option<Range<usize>> {
    let mut paths = PathFinder::new(line);
    let mut from = 0;
    let mut scheme_link = first_scheme_link(line, from);
    while from <= at {
        if scheme_link.as_ref().is_some_and(|it| it.start < from) {
            scheme_link = first_scheme_link(line, from);
        }
        let before_scheme = scheme_link.as_ref().map_or(line.len(), |it| it.start);
        let link = paths
            .first_starting_in(from..before_scheme)
            .or_else(|| scheme_link.clone())?;
        if link.contains(&at) {
            return Some(link);
        }
        from = link.end;
    }
    None
}

/// What reads as a link to someone asking for one over a program that holds the
/// mouse, beyond `link_range`: a word with a slash in it, or a file's name.
pub(crate) fn word_link(line: &str, at: usize) -> Option<(Range<usize>, LinkTarget)> {
    if line.get(at..)?.starts_with(ends_word) {
        return None;
    }
    let before = line[..at].char_indices().rev().find(|it| ends_word(it.1));
    let start = before.map_or(0, |(index, end)| index + end.len_utf8());
    let end = line[at..].find(ends_word).map_or(line.len(), |it| at + it);
    let word = line[start..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);
    let range = start..start + word.len();
    if !range.contains(&at) {
        return None;
    }
    if word.contains('/') && word.contains(char::is_alphabetic) {
        return Some((range, LinkTarget::Printed(word.to_owned())));
    }
    let names_a_file = is_file_name(without_position(word));
    names_a_file.then(|| (range, LinkTarget::FileName(word.to_owned())))
}

fn ends_word(character: char) -> bool {
    const ENDS: [char; 14] = [
        '"', '\'', '`', '(', ')', '[', ']', '{', '}', '<', '>', '|', '│', ',',
    ];
    character.is_whitespace() || ENDS.contains(&character)
}

/// `main.rs` of `main.rs:12:5`.
fn without_position(word: &str) -> &str {
    let without_number = |text: &'_ str| -> Option<usize> {
        let (rest, number) = text.rsplit_once(':')?;
        let is_number = !number.is_empty() && number.bytes().all(|it| it.is_ascii_digit());
        is_number.then_some(rest.len())
    };
    let once = without_number(word).map_or(word, |length| &word[..length]);
    without_number(once).map_or(once, |length| &once[..length])
}

/// One the highlighter reads or of a kind a link may open; `e.g` and `1.2.3`
/// are prose.
fn is_file_name(name: &str) -> bool {
    Language::for_path(name, None).is_some() || names_a_kind_links_open(name)
}

fn first_scheme_link(line: &str, from: usize) -> Option<Range<usize>> {
    let pattern = SCHEME_LINK.as_ref()?;
    pattern.captures_iter(line.get(from..)?).find_map(|found| {
        let (whole, scheme) = (found.get(0)?, found.get(1)?);
        let end = whole.start() + whole.as_str().trim_end_matches([',', '.']).len();
        (end > scheme.end()).then_some(from + whole.start()..from + end)
    })
}

/// Which ends of a line's text were left unread, the line going on past them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct UnreadEnds {
    pub(crate) start: bool,
    pub(crate) end: bool,
}

/// Whether what was left unread of `line` could be part of `link`: nothing
/// that ends every link stands between them.
pub(crate) fn may_be_cut_short(line: &str, link: &Range<usize>, unread: UnreadEnds) -> bool {
    let reaches = |between: Option<&str>| between.is_some_and(|it| !it.contains(ends_any_link));
    unread.start && reaches(line.get(..link.start)) || unread.end && reaches(line.get(link.end..))
}

/// Blank, or a mark no branch of the pattern takes into a link.
fn ends_any_link(character: char) -> bool {
    const LINK_PUNCTUATION: &str = "-.~:/?#@!$&*+,;=%_()[]";
    let is_mark = character.is_ascii_punctuation() && !LINK_PUNCTUATION.contains(character);
    is_mark || character.is_whitespace()
}

/// What a click asks for, before anything is read from disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LinkDestination {
    WebOrMail(Url),
    /// A path or a `file:` URL, for the pane's host to look for.
    OnHost(String),
}

/// `None` where the link may open nothing. A program in the pane wrote it, so
/// the schemes are a short list.
pub(crate) fn destination(target: &LinkTarget) -> Option<LinkDestination> {
    let (LinkTarget::Printed(text) | LinkTarget::Hyperlink(text) | LinkTarget::FileName(text)) =
        target;
    if text.is_empty() || DISGUISING_CHARACTER.as_ref()?.is_match(text) {
        return None;
    }
    if matches!(target, LinkTarget::FileName(_)) {
        return Some(LinkDestination::OnHost(text.clone()));
    }
    let is_printed = matches!(target, LinkTarget::Printed(_));
    match scheme(text) {
        Some(scheme) if scheme.eq_ignore_ascii_case("file") => {
            Some(LinkDestination::OnHost(text.clone()))
        }
        None if is_printed => Some(LinkDestination::OnHost(text.clone())),
        Some(_) if is_printed => web_or_mail_url(text).map(LinkDestination::WebOrMail),
        _ => None,
    }
}

/// A path's `:12` comes after a slash, which no scheme holds.
fn scheme(text: &str) -> Option<&str> {
    let (scheme, _) = text.split_once(':')?;
    let is_scheme = scheme.starts_with(|it: char| it.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|it| it.is_ascii_alphanumeric() || matches!(it, '+' | '-' | '.'));
    is_scheme.then_some(scheme)
}

fn web_or_mail_url(text: &str) -> Option<Url> {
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
        match destination(&LinkTarget::Printed(text.to_owned()))? {
            LinkDestination::WebOrMail(url) => Some(url.into()),
            LinkDestination::OnHost(link) => Some(format!("on host: {link}")),
        }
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
            for text in [
                format!("https://exa{character}mple.com"),
                format!("file:///tmp/no{character}tes.txt"),
                format!("/tmp/no{character}tes.txt"),
            ] {
                assert_eq!(opened(&text), None, "{}", text.escape_unicode());
            }
        }
    }

    #[test]
    fn a_hyperlink_whose_target_the_pane_never_shows_opens_no_web_page_or_mail() {
        for target in ["https://example.com", "mailto:a@example.com"] {
            let hyperlink = LinkTarget::Hyperlink(target.to_owned());
            assert_eq!(destination(&hyperlink), None, "{target}");
        }
    }

    #[test]
    fn a_path_and_a_file_url_are_the_panes_hosts_to_look_for() {
        for text in [
            "src/a.rs:12:5",
            "~/notes",
            "/tmp/a:b",
            "file:///tmp/a",
            "FILE:/a",
        ] {
            assert_eq!(opened(text), Some(format!("on host: {text}")));
        }
    }

    #[test]
    fn a_hyperlink_names_a_file_only_by_a_file_url() {
        let file = LinkTarget::Hyperlink("file:///tmp/a".to_owned());
        let on_host = LinkDestination::OnHost("file:///tmp/a".to_owned());
        assert_eq!(destination(&file), Some(on_host));
        let path = LinkTarget::Hyperlink("/tmp/a".to_owned());
        assert_eq!(destination(&path), None);
    }

    #[test]
    fn a_link_beside_text_left_unread_may_be_cut_short() {
        let line = "ttps://a.b/c.d /e/f \"g/h.i";
        let unread = |start, end| UnreadEnds { start, end };
        let first = 6..14;
        let middle = 15..19;
        let last = 21..26;
        assert!(may_be_cut_short(line, &first, unread(true, false)));
        assert!(!may_be_cut_short(line, &first, unread(false, true)));
        assert!(!may_be_cut_short(line, &middle, unread(true, true)));
        assert!(may_be_cut_short(line, &last, unread(false, true)));
        assert!(!may_be_cut_short(line, &last, unread(true, false)));
    }

    fn word_at<'a>(word: &str, line: &'a str) -> Option<(&'a str, LinkTarget)> {
        let (range, target) = word_link(line, line.find(word).unwrap())?;
        Some((&line[range], target))
    }

    #[test]
    fn a_word_with_a_slash_is_a_link_without_the_punctuation_after_it() {
        let found = |word, line| word_at(word, line).map(|(text, _)| text);
        assert_eq!(found("src", "wrote src/app, then"), Some("src/app"));
        assert_eq!(found("app", "⏺ Update(src/app)."), Some("src/app"));
        assert_eq!(found("(", "⏺ Update(src/app)."), None);
        assert_eq!(found(" app", "src/a. app"), None);
        assert_eq!(found("1/2", "page 1/2 of"), None);
    }

    #[test]
    fn a_bare_file_name_is_a_link_with_its_line_and_column() {
        for name in [
            "README.md",
            "main.rs",
            "main.go",
            "Cargo.lock",
            "App.jsx",
            "Makefile",
            "icon.png",
            "AppModel.swift:42",
            "AppModel.swift:42:7",
        ] {
            let line = format!("Edited \"{name}\", ok");
            let expected = (name, LinkTarget::FileName(name.to_owned()));
            assert_eq!(word_at(name, &line), Some(expected), "{name}");
        }
        assert_eq!(
            destination(&LinkTarget::FileName("a.swift:42".to_owned())),
            Some(LinkDestination::OnHost("a.swift:42".to_owned()))
        );
    }

    #[test]
    fn prose_and_member_access_are_no_file_names() {
        for (word, line) in [
            ("changed", "I changed three files."),
            ("e.g", "a tool, e.g. ripgrep"),
            ("1.2.3", "version 1.2.3 is out"),
            ("12", "12 tests passed"),
            ("self.window", "    self.window = nil"),
            ("user.id", "  let id = user.id"),
            ("process.env", "console.log(process.env)"),
            (".ignore", "    handler.policy = .ignore"),
            ("dockerfile.Parse", "  ast, err := dockerfile.Parse(r)"),
            ("Keynote.app", "open Keynote.app now"),
        ] {
            assert_eq!(word_at(word, line), None, "{word}");
        }
    }
}
