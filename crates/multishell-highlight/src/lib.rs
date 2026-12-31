//! Tree-sitter highlighting for file tabs, diffs and rendered Markdown's code blocks. Why each
//! choice went as it did: docs/design/files/syntax-highlighting.md.
#![cfg_attr(
    test,
    allow(
        clippy::string_slice,
        reason = "a panic is how a test fails, and what it leaves behind goes with its folder"
    )
)]

mod bytes;
mod captures;
mod grammar;
mod highlighter;
mod injection;
mod input;
mod language;
mod ranges;
mod role;
mod span;

pub use highlighter::Highlighter;
pub use injection::decoded_text;
pub use language::Language;
pub use role::Role;
pub use span::Span;
