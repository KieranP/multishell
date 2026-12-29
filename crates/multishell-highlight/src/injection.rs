//! Where an HTML, Svelte or Markdown tree holds another language. The queries are ours:
//! Svelte's injection file is Neovim's and inherits one no grammar ships.

mod attributes;
mod block_head;
mod character_references;
mod element_language;
mod markdown;
mod markup;
mod svelte;
mod wrapped;

use std::ops::Range;

use tree_sitter::{Node, Query, QueryError, Tree};

pub(crate) use character_references::DecodedText;
pub use character_references::decoded_text;
pub(crate) use markdown::{fence_name, fence_prefix};
pub(crate) use wrapped::Wrapped;

use markdown::MarkdownCapture;
use markup::MarkupCapture;

use crate::Language;
use crate::bytes::blanked;
use crate::captures::captures;
use crate::ranges::{meets_any, subtract};

/// A language whose files hold others: markup in its elements and attributes, Markdown in its
/// fenced code blocks and HTML blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Host {
    Markdown,
    Markup(Markup),
}

/// A language whose files hold scripts and styles. A new one is a case each reader's `match`
/// must answer for, not a check it may miss.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Markup {
    Html,
    Svelte,
}

fn first_child_of_kind<'tree>(node: Node<'tree>, kind: &str) -> Option<Node<'tree>> {
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .find(|child| child.kind() == kind)
}

impl Host {
    /// Exhaustive, so a new language must say whether it hosts others.
    pub(crate) fn of(language: Language) -> Option<Self> {
        use Language::*;
        match language {
            Html => Some(Self::Markup(Markup::Html)),
            Markdown => Some(Self::Markdown),
            Svelte => Some(Self::Markup(Markup::Svelte)),
            Bash | C | Cpp | CSharp | Css | Diff | Dockerfile | Fish | GitAttributes | Go | Hcl
            | Ini | Java | JavaScript | Json | Json5 | Kotlin | Makefile | Php | Python | Ruby
            | Rust | Scss | Sql | Swift | Toml | Tsx | TypeScript | Xml | Yaml | Zig => None,
        }
    }
}

/// The query that finds a host's injections, kept with the host it was built for so a
/// highlight never pairs it with another.
pub(crate) enum InjectionQuery {
    Markdown(HostQuery<MarkdownCapture>),
    Markup(Markup, HostQuery<MarkupCapture>),
}

impl InjectionQuery {
    pub(crate) fn new(
        host: Host,
        grammar: &tree_sitter::Language,
    ) -> Result<Self, InjectionQueryError> {
        Ok(match host {
            Host::Markdown => Self::Markdown(HostQuery::new(
                markdown::QUERY,
                MarkdownCapture::named,
                grammar,
            )?),
            Host::Markup(markup) => Self::Markup(
                markup,
                HostQuery::new(&markup::query(markup), MarkupCapture::named, grammar)?,
            ),
        })
    }
}

/// A query and what each of its captures finds, by capture index.
pub(crate) struct HostQuery<Capture> {
    query: Query,
    captures: Vec<Capture>,
}

impl<Capture: Copy> HostQuery<Capture> {
    fn new(
        source: &str,
        named: fn(&str) -> Option<Capture>,
        grammar: &tree_sitter::Language,
    ) -> Result<Self, InjectionQueryError> {
        let query = Query::new(grammar, source)?;
        let captures = query
            .capture_names()
            .iter()
            .map(|name| {
                named(name).ok_or_else(|| InjectionQueryError::UnknownCapture((*name).to_owned()))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { query, captures })
    }

    fn captured<'tree>(
        &self,
        tree: &'tree Tree,
        text: &str,
        kept: Option<&[Range<usize>]>,
    ) -> impl Iterator<Item = (Capture, Node<'tree>)> {
        captures(&self.query, tree, text, kept, |_| true)
            .into_iter()
            .filter_map(|found| Some((*self.captures.get(found.index as usize)?, found.node)))
    }
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum InjectionQueryError {
    #[error(transparent)]
    Query(#[from] QueryError),
    #[error("the query names {0}, a capture no injection reads")]
    UnknownCapture(String),
}

/// Part of a file in another language, in byte offsets, parsed inside an uncoloured prefix and
/// suffix; its ascending `host_ranges` are blanked for the parse and keep the file's colours.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Injection {
    pub(crate) range: Range<usize>,
    pub(crate) language: Language,
    pub(crate) prefix: &'static str,
    pub(crate) suffix: &'static str,
    pub(crate) decodes_character_references: bool,
    /// A quote's markers and a list's indent, blanked for the parse.
    pub(crate) line_markers: Vec<Range<usize>>,
    pub(crate) host_ranges: Vec<Range<usize>>,
}

impl Injection {
    fn new(range: Range<usize>, language: Language) -> Self {
        Self {
            range,
            language,
            prefix: "",
            suffix: "",
            decodes_character_references: false,
            line_markers: Vec::new(),
            host_ranges: Vec::new(),
        }
    }

    fn wrapped_in(self, prefix: &'static str, suffix: &'static str) -> Self {
        Self {
            prefix,
            suffix,
            ..self
        }
    }

    /// Where its colours land: `range` less `host_ranges`.
    pub(crate) fn injected_ranges(&self) -> Vec<Range<usize>> {
        subtract(&self.range, &self.host_ranges)
    }

    /// Whether any of its injected ranges meets one of `kept`, ascending.
    pub(crate) fn reaches(&self, kept: &[Range<usize>]) -> bool {
        self.injected_ranges()
            .iter()
            .any(|range| meets_any(kept, range))
    }

    /// Its text with `line_markers` and `host_ranges` as spaces, so offsets line up; none where
    /// its range is not whole characters of `text`.
    pub(crate) fn source(&self, text: &str) -> Option<String> {
        let own = text.get(self.range.clone())?;
        let start = self.range.start;
        let blanks = self
            .line_markers
            .iter()
            .chain(&self.host_ranges)
            .map(|blank| blank.start.saturating_sub(start)..blank.end.saturating_sub(start));
        Some(blanked(own, blanks, |_| false))
    }
}

/// What a host's injection query finds: injections, and keywords Svelte's grammar leaves in a
/// block head, `then` in `{#await p then v}`.
#[derive(Default)]
pub(crate) struct Injections {
    pub(crate) injections: Vec<Injection>,
    pub(crate) keywords: Vec<Range<usize>>,
}

impl Injections {
    fn push(&mut self, injection: Option<Injection>) {
        self.injections.extend(injection);
    }

    fn append(&mut self, mut other: Self) {
        self.injections.append(&mut other.injections);
        self.keywords.append(&mut other.keywords);
    }
}

/// Where `kept` is given, only the injections that may reach one, though Svelte's expression
/// language and Markdown's HTML blocks are read from the whole file.
pub(crate) fn find(
    tree: &Tree,
    text: &str,
    query: &InjectionQuery,
    kept: Option<&[Range<usize>]>,
) -> Injections {
    match query {
        InjectionQuery::Markdown(query) => {
            markdown::injections(query.captured(tree, text, None), tree, text, kept)
        }
        InjectionQuery::Markup(markup, query) => {
            markup::injections(query.captured(tree, text, kept), tree, text, *markup, kept)
        }
    }
}

#[cfg(test)]
mod probe {
    use std::ops::Range;

    use tree_sitter::Parser;

    use super::{Injection, find};
    use crate::Language;
    use crate::grammar::Grammars;
    use crate::input::grammar_input;

    pub(super) fn injections_within(
        text: &str,
        language: Language,
        kept: Option<&[Range<usize>]>,
    ) -> Vec<Injection> {
        let grammar = Grammars::shared()
            .get(language)
            .expect("every grammar compiles");
        let mut parser = Parser::new();
        parser
            .set_language(&grammar.tree_sitter_language)
            .expect("every grammar's ABI is one the runtime reads");
        let tree = parser
            .parse(grammar_input(text, language).as_ref(), None)
            .expect("a parse with no timeout finishes");
        let query = grammar
            .injections
            .as_ref()
            .expect("a host language has an injection query");
        find(&tree, text, query, kept).injections
    }

    pub(super) fn injections(text: &str, language: Language) -> Vec<Injection> {
        injections_within(text, language, None)
    }

    pub(super) fn languages(text: &str, language: Language) -> Vec<Language> {
        injections(text, language)
            .into_iter()
            .map(|injection| injection.language)
            .collect()
    }

    /// The byte range of line `line`, counted from 0, without its newline.
    pub(super) fn line(text: &str, line: usize) -> Range<usize> {
        let mut start = 0;
        for (index, row) in text.split('\n').enumerate() {
            if index == line {
                return start..start + row.len();
            }
            start += row.len() + 1;
        }
        start..start
    }

    pub(super) fn range_of(text: &str, word: &str) -> Range<usize> {
        let start = text.find(word).expect("the word is in the text");
        start..start + word.len()
    }
}

#[cfg(test)]
mod tests {
    use super::probe::{injections_within, languages, line, range_of};
    use crate::Language;
    use crate::grammar::Grammars;
    use crate::highlighter::probe::role;
    use crate::{Language::*, Role};

    #[test]
    fn a_svelte_script_is_highlighted_as_javascript() {
        let text = "<script>\n  let count = 1;\n</script>\n<p>hi</p>";

        assert_eq!(role("let", text, Svelte), Some(Role::Keyword));
        assert_eq!(role("1", text, Svelte), Some(Role::Number));
    }

    #[test]
    fn a_svelte_script_marked_typescript_is_highlighted_as_typescript() {
        let text = "<script lang=\"ts\">\n  interface Props { a: string }\n</script>";

        assert_eq!(role("interface", text, Svelte), Some(Role::Keyword));
    }

    #[test]
    fn a_svelte_style_is_highlighted_as_css() {
        let text = "<p>hi</p>\n<style>\n  p { width: 10px; }\n</style>";

        assert_eq!(role("10", text, Svelte), Some(Role::Number));
    }

    #[test]
    fn a_styles_property_names_are_coloured_inline_and_in_scss() {
        let inline = "<div style=\"color: red\"></div>";
        let scss = "<style lang=\"scss\">$a: 1px; p { width: $a; }</style>";

        assert_eq!(role("color", inline, Svelte), Some(Role::Attribute));
        assert_eq!(role("width", scss, Svelte), Some(Role::Attribute));
    }

    #[test]
    fn an_html_script_and_style_are_highlighted_in_their_languages() {
        let text = "<style>p { width: 10px; }</style>\n<script>const a = 1;</script>";

        assert_eq!(role("const", text, Html), Some(Role::Keyword));
        assert_eq!(role("10", text, Html), Some(Role::Number));
    }

    #[test]
    fn an_empty_script_or_style_is_not_injected() {
        let text = "<script src=\"a.js\"></script><style></style><script> </script>";

        assert_eq!(languages(text, Html), [JavaScript]);
    }

    #[test]
    fn a_svelte_script_nested_in_markup_follows_svelte_rules() {
        let nested = "<div><script lang=\"ts\">interface A {}</script></div>";

        assert_eq!(role("interface", nested, Svelte), Some(Role::Keyword));
    }

    #[test]
    fn a_svelte_script_below_an_unclosed_block_keeps_its_lang() {
        let text = "{#if a}\n<p>x</p>\n<script lang=\"ts\">\ninterface Foo {}\n</script>";

        assert_eq!(role("interface", text, Svelte), Some(Role::Keyword));
    }

    #[test]
    fn a_svelte_style_in_scss_is_highlighted_as_scss() {
        let text = "<style lang=\"scss\">\n  $gap: 4px;\n  p { color: red; }\n</style>";

        assert_eq!(role("4", text, Svelte), Some(Role::Number));
        assert_eq!(role("red", text, Svelte), Some(Role::String));
    }

    #[test]
    fn a_less_style_is_left_plain() {
        let text = "<style lang=\"less\">p { width: 10px; }</style>";

        assert_eq!(role("10", text, Svelte).unwrap_or(Role::Plain), Role::Plain);
    }

    #[test]
    fn an_injected_span_counts_from_the_start_of_the_whole_file() {
        let text = "<p>🙂</p><script>const a = 1;</script>";
        let spans = crate::highlighter::probe::spans(text, Svelte);

        assert!(
            spans.iter().any(|span| {
                span.role == Role::Keyword && span.range == range_of(text, "const")
            })
        );
    }

    #[test]
    fn only_the_injections_reaching_a_kept_range_are_found() {
        let text = "<script>var a</script>\n<p onclick=\"go()\">x</p>\n<script>let b</script>";

        let found = injections_within(text, Html, Some(&[line(text, 2)]));

        assert_eq!(
            found
                .iter()
                .map(|found| found.range.clone())
                .collect::<Vec<_>>(),
            [range_of(text, "let b")]
        );
    }

    #[test]
    fn an_element_spanning_two_kept_ranges_is_found_once() {
        let text = "<script>\nvar a\nvar b\nvar c\n</script>";
        let kept = [line(text, 1), line(text, 3)];

        assert_eq!(injections_within(text, Html, Some(&kept)).len(), 1);
    }

    #[test]
    fn every_injection_query_compiles_where_a_language_has_one() {
        for &language in Language::ALL {
            if super::Host::of(language).is_some() {
                assert!(
                    Grammars::shared()
                        .get(language)
                        .expect("every grammar compiles")
                        .injections
                        .is_some(),
                    "{language:?}"
                );
            }
        }
    }
}
