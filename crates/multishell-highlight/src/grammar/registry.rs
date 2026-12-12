use std::sync::{Arc, LazyLock};

use super::Grammar;
use crate::Language;
use crate::compile_once::CompileOnce;

/// `None` where the grammar would not compile, a test standing in for one that fails.
type Compiler = dyn Fn(Language) -> Option<Grammar> + Send + Sync;

/// Every language's grammar, compiled when first asked for and kept once it compiles; one that
/// would not compile is tried again on the next ask, so a failed read costs a single highlight.
pub(crate) struct Grammars {
    compile: Box<Compiler>,
    slots: [CompileOnce<Arc<Grammar>>; Language::ALL.len()],
}

static SHARED: LazyLock<Grammars> = LazyLock::new(|| {
    Grammars::compiling_with(|language| {
        Grammar::compile(language)
            .inspect_err(|error| log::error!("{error}"))
            .ok()
    })
});

impl Grammars {
    pub(crate) fn shared() -> &'static Self {
        &SHARED
    }

    pub(crate) fn compiling_with(
        compile: impl Fn(Language) -> Option<Grammar> + Send + Sync + 'static,
    ) -> Self {
        Self {
            compile: Box::new(compile),
            slots: std::array::from_fn(|_| CompileOnce::new()),
        }
    }

    pub(crate) fn get(&self, language: Language) -> Option<Arc<Grammar>> {
        self.slots[language as usize].get_or_compile(|| (self.compile)(language).map(Arc::new))
    }
}
