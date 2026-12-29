mod holes;

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use tree_sitter::{Parser, Tree};

use crate::captures::captures;
use crate::grammar::{CaptureMeaning, Grammar, Grammars};
use crate::injection::{self, DecodedText, Injection, Wrapped};
use crate::input::grammar_input;
use crate::ranges::{shifted_back_within, shifted_by, subtract};
use crate::{Language, Role, Span};
use holes::{Hole, Holes};

/// A grammar and the parser set to it, for one language.
struct Loaded<'grammars> {
    grammar: &'grammars Grammar,
    parser: Parser,
}

/// One job's parsers, so a Svelte file's thousands of injections share them. Make one per job,
/// as a grammar that failed is tried again only by the next; blocking, so run it off the UI.
pub struct Highlighter<'grammars> {
    grammars: &'grammars Grammars,
    /// `None` where the grammar would not compile or its parser refused it.
    loaded: HashMap<Language, Option<Loaded<'grammars>>>,
}

impl Default for Highlighter<'static> {
    fn default() -> Self {
        Self::new()
    }
}

impl Highlighter<'static> {
    pub fn new() -> Self {
        Highlighter::with_grammars(Grammars::shared())
    }
}

impl<'grammars> Highlighter<'grammars> {
    fn with_grammars(grammars: &'grammars Grammars) -> Self {
        Self {
            grammars,
            loaded: HashMap::new(),
        }
    }

    /// Runs in text order that do not overlap; none where the grammar would not load.
    pub fn highlight(&mut self, text: &str, language: Language) -> Vec<Span> {
        Span::runs(&self.overlapping_spans(text, language, None), text.len())
    }

    /// As `highlight`, but only from matches reaching one of `kept`, which ascend and do not
    /// overlap, and only the injections reaching one parsed.
    pub fn highlight_within(
        &mut self,
        text: &str,
        language: Language,
        kept: &[Range<usize>],
    ) -> Vec<Span> {
        // Nothing to keep leaves nothing to parse.
        if kept.is_empty() {
            return Vec::new();
        }
        Span::runs(
            &self.overlapping_spans(text, language, Some(kept)),
            text.len(),
        )
    }

    /// As `highlight`, for a rendered Markdown page's code block, read alone in the language its
    /// fence names; none where the fence names no grammar here.
    pub fn code_block_runs(&mut self, code: &str, fence_info: &str) -> Vec<Span> {
        let fence_name = injection::fence_name(fence_info);
        let Some(language) = Language::for_code_fence(fence_name) else {
            return Vec::new();
        };
        let prefix = injection::fence_prefix(language, code);
        let spans: Vec<Span> = self
            .overlapping_spans(&format!("{prefix}{code}"), language, None)
            .into_iter()
            .map(|span| Span {
                range: shifted_back_within(&span.range, prefix.len(), code.len()),
                ..span
            })
            .filter(|span| !span.range.is_empty())
            .collect();
        Span::runs(&spans, code.len())
    }

    /// Spans in the order they apply, a later one winning where they overlap, each injection's
    /// after its host's.
    fn overlapping_spans(
        &mut self,
        text: &str,
        language: Language,
        kept: Option<&[Range<usize>]>,
    ) -> Vec<Span> {
        let Some(loaded) = self.load(language) else {
            return Vec::new();
        };
        let Some(tree) = loaded
            .parser
            .parse(grammar_input(text, language).as_ref(), None)
        else {
            return Vec::new();
        };
        let grammar = loaded.grammar;
        self.tree_spans(&tree, text, grammar, kept)
    }

    fn load(&mut self, language: Language) -> Option<&mut Loaded<'grammars>> {
        let grammars = self.grammars;
        self.loaded
            .entry(language)
            .or_insert_with(|| {
                let grammar = grammars.get(language)?;
                let mut parser = Parser::new();
                parser
                    .set_language(&grammar.tree_sitter_language)
                    .inspect_err(|error| {
                        log::error!("the parser refuses {language:?}'s grammar: {error}")
                    })
                    .ok()?;
                Some(Loaded { grammar, parser })
            })
            .as_mut()
    }

    fn tree_spans(
        &mut self,
        tree: &Tree,
        text: &str,
        grammar: &Grammar,
        kept: Option<&[Range<usize>]>,
    ) -> Vec<Span> {
        let host_spans = host_spans(tree, text, grammar, kept);
        let Some(query) = &grammar.injections else {
            return host_spans;
        };
        let found = injection::find(tree, text, query, kept);
        let mut injected = Vec::new();
        let mut line_markers: HashSet<Range<usize>> = HashSet::new();
        for injection in found
            .injections
            .iter()
            .filter(|injection| kept.is_none_or(|kept| injection.reaches(kept)))
        {
            injected.extend(self.injected_spans(injection, text));
            line_markers.extend(injection.line_markers.iter().cloned());
        }
        // A quote's or list's markers inside an injection keep their colour over its plain span.
        let line_marker_spans: Vec<Span> = host_spans
            .iter()
            .filter(|span| line_markers.contains(&span.range))
            .cloned()
            .collect();
        let keywords = found
            .keywords
            .into_iter()
            .map(|range| Span::new(range, Role::Keyword));
        host_spans
            .into_iter()
            .chain(injected)
            .chain(keywords)
            .chain(line_marker_spans)
            .collect()
    }

    /// An injection parsed on its own over a plain span, which clears a host's colour such as
    /// an attribute's string; none where its grammar would not load, so the host's stays.
    fn injected_spans(&mut self, injection: &Injection, text: &str) -> Vec<Span> {
        let Some(loaded) = self.load(injection.language) else {
            return Vec::new();
        };
        let Some(source) = injection.source(text) else {
            return Vec::new();
        };
        let decoded = (injection.decodes_character_references && source.contains('&'))
            .then(|| DecodedText::new(&source));
        let body = decoded
            .as_ref()
            .map_or(source.as_str(), |decoded| &decoded.text);
        let grammar = loaded.grammar;
        let Some(Wrapped {
            text: wrapped,
            tree,
        }) = Wrapped::parse(body, injection, &mut loaded.parser)
        else {
            return Vec::new();
        };
        let parsed = self.tree_spans(&tree, &wrapped, grammar, None);
        let in_file: Vec<Span> = parsed
            .into_iter()
            .filter_map(|span| {
                let in_body = shifted_back_within(&span.range, injection.prefix.len(), body.len());
                let in_source = decoded
                    .as_ref()
                    .map_or(in_body.clone(), |decoded| decoded.source_range(&in_body));
                (!in_source.is_empty())
                    .then(|| Span::new(shifted_by(&in_source, injection.range.start), span.role))
            })
            .collect();
        let plain = injection
            .injected_ranges()
            .into_iter()
            .map(|range| Span::new(range, Role::Plain));
        plain
            .chain(clipped(in_file, &injection.host_ranges))
            .collect()
    }
}

/// A file's own spans in its query's pattern order, without its injections'.
fn host_spans(
    tree: &Tree,
    text: &str,
    grammar: &Grammar,
    kept: Option<&[Range<usize>]>,
) -> Vec<Span> {
    let locals = grammar
        .local_names
        .as_ref()
        .map(|names| names.declared_in(tree, text));
    let names_a_local = |node: &tree_sitter::Node<'_>| {
        locals.as_ref().is_some_and(|locals| {
            text.get(node.byte_range())
                .is_some_and(|name| locals.contains(name))
        })
    };
    let found = captures(&grammar.highlights, tree, text, kept, |matched| {
        let skips_locals = grammar.skips_locals.get(matched.pattern_index);
        skips_locals != Some(&true)
            || !matched
                .captures()
                .iter()
                .any(|capture| names_a_local(&capture.node))
    });
    let mut captured: Vec<(usize, Span)> = Vec::new();
    let mut holes = Vec::new();
    for capture in found {
        let range = capture.node.byte_range();
        if range.is_empty() {
            continue;
        }
        let Some(meaning) = grammar.meanings.get(capture.index as usize) else {
            continue;
        };
        match meaning {
            CaptureMeaning::Highlight(role) => {
                captured.push((capture.pattern, Span::new(range, *role)));
            }
            CaptureMeaning::EmbeddedCode => holes.push(Hole {
                pattern: capture.pattern,
                range,
            }),
            CaptureMeaning::Nothing => {}
        }
    }
    // Stable, so captures of one pattern keep their order.
    captured.sort_by_key(|(pattern, _)| *pattern);
    let holes = Holes::new(holes);
    if holes.is_empty() {
        captured.into_iter().map(|(_, span)| span).collect()
    } else {
        captured
            .into_iter()
            .flat_map(|(pattern, span)| holes.cut(span, pattern))
            .collect()
    }
}

/// A comment or string can run across a host range, which keeps the host's colour.
fn clipped(spans: Vec<Span>, host_ranges: &[Range<usize>]) -> Vec<Span> {
    if host_ranges.is_empty() {
        return spans;
    }
    spans
        .into_iter()
        .flat_map(|span| {
            subtract(&span.range, host_ranges)
                .into_iter()
                .map(move |range| Span::new(range, span.role))
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod probe {
    use std::ops::Range;

    use crate::{Highlighter, Language, Role, Span};

    pub(crate) fn spans(text: &str, language: Language) -> Vec<Span> {
        Highlighter::new().overlapping_spans(text, language, None)
    }

    pub(crate) fn role(word: &str, text: &str, language: Language) -> Option<Role> {
        role_in(word, text, &spans(text, language))
    }

    /// The role of the last span covering the first `word` in `text`.
    pub(crate) fn role_in(word: &str, text: &str, spans: &[Span]) -> Option<Role> {
        let start = text
            .find(word)
            .unwrap_or_else(|| panic!("{word} is not in the text"));
        role_over(start..start + word.len(), spans)
    }

    /// As `role_in`, for the last `word` in `text`.
    pub(crate) fn role_of_last(word: &str, text: &str, spans: &[Span]) -> Option<Role> {
        let start = text
            .rfind(word)
            .unwrap_or_else(|| panic!("{word} is not in the text"));
        role_over(start..start + word.len(), spans)
    }

    /// The role of the last span holding the byte at `offset`.
    pub(crate) fn role_at_offset(offset: usize, spans: &[Span]) -> Option<Role> {
        spans
            .iter()
            .rfind(|span| span.range.contains(&offset))
            .map(|span| span.role)
    }

    fn role_over(range: Range<usize>, spans: &[Span]) -> Option<Role> {
        spans
            .iter()
            .rfind(|span| span.range.start <= range.start && span.range.end >= range.end)
            .map(|span| span.role)
    }
}

#[cfg(test)]
mod tests;
