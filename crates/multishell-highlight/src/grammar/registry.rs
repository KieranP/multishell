use std::sync::LazyLock;

// std's `OnceLock::get_or_try_init` is not stable.
use once_cell::sync::OnceCell;

use super::Grammar;
use crate::Language;

/// `None` where the grammar would not compile, a test standing in for one that fails.
type Compiler = dyn Fn(Language) -> Option<Grammar> + Send + Sync;

/// Every language's grammar, compiled when first asked for and kept once it compiles; one that
/// would not compile is tried again on the next ask, so a failed read costs a single highlight.
pub(crate) struct Grammars {
    compile: Box<Compiler>,
    slots: [OnceCell<Grammar>; Language::ALL.len()],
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
            slots: std::array::from_fn(|_| OnceCell::new()),
        }
    }

    pub(crate) fn get(&self, language: Language) -> Option<&Grammar> {
        let slot = self.slots.get(language as usize)?;
        slot.get_or_try_init(|| (self.compile)(language).ok_or(()))
            .ok()
    }
}
