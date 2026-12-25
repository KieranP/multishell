use tree_sitter::{Parser, Tree};

use super::Injection;
use crate::Language;
use crate::input::grammar_input;

const COMMENT_OPENER: &str = "/*";
const COMMENT_CLOSER: &str = "*/";

/// An injection's body between its prefix and suffix, parsed as its grammar reads it.
pub(crate) struct Wrapped {
    pub(crate) text: String,
    pub(crate) tree: Tree,
}

impl Wrapped {
    /// A `/*` a CSS body leaves open would swallow the suffix, so it is closed first where that
    /// parses clean: CSS ends an open comment at the end of its input, JavaScript errs.
    pub(crate) fn parse(body: &str, injection: &Injection, parser: &mut Parser) -> Option<Self> {
        let text = format!("{}{body}{}", injection.prefix, injection.suffix);
        let tree = parser.parse(grammar_input(&text, injection.language).as_ref(), None)?;
        let reparses = injection.language == Language::Css
            && tree.root_node().has_error()
            && leaves_comment_open(body);
        if !reparses {
            return Some(Self { text, tree });
        }
        let closed = format!(
            "{}{body}{COMMENT_CLOSER}{}",
            injection.prefix, injection.suffix
        );
        match parser.parse(&closed, None) {
            Some(closed_tree) if !closed_tree.root_node().has_error() => Some(Self {
                text: closed,
                tree: closed_tree,
            }),
            _ => Some(Self { text, tree }),
        }
    }
}

/// Read forward, as CSS reads it, so the `/*` inside `*/*` opens nothing.
fn leaves_comment_open(body: &str) -> bool {
    let mut rest = body;
    while let Some(opener) = rest.find(COMMENT_OPENER) {
        let after = &rest[opener + COMMENT_OPENER.len()..];
        let Some(closer) = after.find(COMMENT_CLOSER) else {
            return true;
        };
        rest = &after[closer + COMMENT_CLOSER.len()..];
    }
    false
}

#[cfg(test)]
mod tests {
    use super::leaves_comment_open;

    #[test]
    fn a_comment_opened_last_and_never_closed_is_left_open() {
        assert!(leaves_comment_open("color: red; /* a */ /* b"));
    }

    #[test]
    fn a_comment_closed_right_before_a_star_is_not_left_open() {
        assert!(!leaves_comment_open("color: red; /* a */* b"));
    }

    #[test]
    fn a_comment_whose_opener_shares_its_star_with_a_closer_is_left_open() {
        assert!(leaves_comment_open("color: red; /*/ b"));
    }
}
