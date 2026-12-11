use std::collections::HashSet;

use tree_sitter::{Query, QueryError, Tree};

use crate::captures::captures;

const DEFINITION: &str = "local.definition";

/// The names a file declares, by its grammar's locals query: what `#is-not? local` asks.
/// File-wide rather than per scope, so a name declared anywhere is local everywhere.
pub(crate) struct LocalNames {
    query: Query,
    definition: Option<u32>,
}

impl LocalNames {
    /// Only the definitions are kept: the reference pattern captures every name in the file,
    /// which took a 1 MiB JavaScript file from 4.12 s to 4.60 s in a debug build.
    pub(super) fn new(source: &str, language: &tree_sitter::Language) -> Result<Self, QueryError> {
        let query = Query::new(
            language,
            &source.replace("(identifier) @local.reference", ""),
        )?;
        let definition = query.capture_index_for_name(DEFINITION);
        Ok(Self { query, definition })
    }

    pub(crate) fn declared_in<'text>(&self, tree: &Tree, text: &'text str) -> HashSet<&'text str> {
        let Some(definition) = self.definition else {
            return HashSet::new();
        };
        captures(&self.query, tree, text, None, |_| true)
            .into_iter()
            .filter(|capture| capture.index == definition)
            .filter_map(|capture| text.get(capture.node.byte_range()))
            .collect()
    }
}
