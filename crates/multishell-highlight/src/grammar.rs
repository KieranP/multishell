mod capture_meaning;
mod corrections;
mod locals;
mod registry;
mod source;

use tree_sitter::{Query, QueryError};

pub(crate) use capture_meaning::CaptureMeaning;
pub(crate) use registry::Grammars;

use crate::Language;
use crate::injection::{Host, InjectionQuery};
use locals::LocalNames;

#[derive(Debug, thiserror::Error)]
#[error("{language:?}'s {query} query does not compile: {error}")]
pub(crate) struct GrammarError {
    language: Language,
    query: &'static str,
    #[source]
    error: QueryError,
}

/// A language's grammar with its queries compiled against it, which costs about 100 ms, so it
/// is made once a language and kept.
pub(crate) struct Grammar {
    pub(crate) tree_sitter_language: tree_sitter::Language,
    pub(crate) highlights: Query,
    /// By capture index, so a file's 200,000 captures map no name to a role each.
    pub(crate) meanings: Vec<CaptureMeaning>,
    /// By pattern index: whether a match is dropped where a capture names a local.
    pub(crate) skips_locals: Vec<bool>,
    pub(crate) local_names: Option<LocalNames>,
    pub(crate) injections: Option<InjectionQuery>,
}

impl Grammar {
    pub(crate) fn compile(language: Language) -> Result<Self, GrammarError> {
        let source = source::of(language);
        let highlights = [source.highlights, corrections::of(language)].concat();
        let error = |query| {
            move |error| GrammarError {
                language,
                query,
                error,
            }
        };
        let query =
            Query::new(&source.grammar, &highlights.join("\n")).map_err(error("highlights"))?;
        let local_names = match source.locals {
            [] => None,
            locals => Some(
                LocalNames::new(&locals.join("\n"), &source.grammar).map_err(error("locals"))?,
            ),
        };
        Ok(Self::new(language, source.grammar, query, local_names))
    }

    fn new(
        language: Language,
        grammar: tree_sitter::Language,
        highlights: Query,
        local_names: Option<LocalNames>,
    ) -> Self {
        let meanings = highlights
            .capture_names()
            .iter()
            .map(|name| CaptureMeaning::of(name, language))
            .collect();
        let skips_locals = (0..highlights.pattern_count())
            .map(|pattern| {
                highlights
                    .property_predicates(pattern)
                    .iter()
                    .any(|(property, is_positive)| !is_positive && &*property.key == "local")
            })
            .collect();
        Self {
            injections: injection_query(language, &grammar),
            tree_sitter_language: grammar,
            highlights,
            meanings,
            skips_locals,
            local_names,
        }
    }
}

/// A broken injection query costs only the injections, not the file's colour, so it is logged
/// rather than failing the grammar.
fn injection_query(language: Language, grammar: &tree_sitter::Language) -> Option<InjectionQuery> {
    let host = Host::of(language)?;
    InjectionQuery::new(host, grammar)
        .inspect_err(|error| {
            log::error!("{language:?}'s injection query does not compile: {error}")
        })
        .ok()
}

#[cfg(test)]
mod tests {
    use super::Grammar;
    use crate::Language;

    #[test]
    fn no_query_uses_a_lua_pattern_which_the_runtime_lets_every_match_through() {
        for &language in Language::ALL {
            for query in super::source::of(language).highlights {
                assert!(!query.contains("lua-match? "), "{language:?}");
            }
        }
    }

    #[test]
    fn every_grammar_compiles_with_its_query() {
        for &language in Language::ALL {
            if let Err(error) = Grammar::compile(language) {
                panic!("{error}");
            }
        }
    }

    #[test]
    fn every_grammar_is_one_the_runtime_reads() {
        for &language in Language::ALL {
            let grammar = Grammar::compile(language).expect("every grammar compiles");
            assert!(
                tree_sitter::Parser::new()
                    .set_language(&grammar.tree_sitter_language)
                    .is_ok(),
                "{language:?}"
            );
        }
    }
}
