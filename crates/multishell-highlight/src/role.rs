use strum::VariantArray;

use crate::Language;

/// What a highlighted range is, which the theme's `file` section colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, VariantArray)]
pub enum Role {
    /// A diff's added line, coloured as a file tab marks one.
    Added,
    Attribute,
    /// A context diff's `!` line, coloured as the git badge marks a changed file.
    Changed,
    Comment,
    Function,
    Keyword,
    /// A number, a boolean or a built-in constant.
    Number,
    /// Clears what it covers and colours nothing: `variable`, `operator` and the like.
    Plain,
    Punctuation,
    Removed,
    String,
    Type,
}

impl Role {
    pub const ALL: &[Self] = Self::VARIANTS;
}

/// What a query's capture name asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CaptureMeaning {
    Highlight(Role),
    /// Code inside a string's interpolation: a hole in the string's colour, not a colour.
    EmbeddedCode,
    /// A spell checker's mark, a parse error whose plain span would clear the colours inside
    /// it, or a name starting `_` that only feeds a predicate.
    Nothing,
}

impl CaptureMeaning {
    /// By the name's first component, but for exceptions, some of which vary by grammar.
    pub(crate) fn of(name: &str, language: Language) -> Self {
        if matches!(name, "error" | "spell") || name.starts_with('_') {
            return Self::Nothing;
        }
        if matches!(name, "embedded" | "none") {
            return Self::EmbeddedCode;
        }
        let role = exception_in(language, name)
            .or_else(|| exception(name))
            .unwrap_or_else(|| {
                let first = name.split('.').next().unwrap_or(name);
                by_first_component(first)
            });
        Self::Highlight(role)
    }
}

/// HTML's and Svelte's `constant` is the doctype, Fish's and Dockerfile's a variable; CSS's
/// `property` a property or selector name, and XML's an attribute name.
fn exception_in(language: Language, name: &str) -> Option<Role> {
    use Language::*;
    Some(match (language, name) {
        (Swift, "constructor") => Role::Keyword,
        (Html | Svelte, "constant") => Role::Keyword,
        (Css | Scss | Xml, "property") => Role::Attribute,
        (Xml, "markup.link") => Role::String,
        (Fish | Dockerfile, "constant") => Role::Plain,
        _ => return None,
    })
}

/// Names whose first component misleads: `variable.builtin` is `self`, `text.title` a heading,
/// `character.special` Swift's `_`, `type.qualifier` Svelte's `{@const}` and SQL's `LOCAL`.
fn exception(name: &str) -> Option<Role> {
    Some(match name {
        "character.special" | "string.special.key" => Role::Plain,
        "variable.builtin" | "text.title" | "type.qualifier" => Role::Keyword,
        "text.uri" | "text.literal" => Role::String,
        "constructor" => Role::Type,
        "text.reference" => Role::Function,
        "diff.plus" => Role::Added,
        "diff.minus" => Role::Removed,
        "diff.delta" => Role::Changed,
        _ => return None,
    })
}

/// Kotlin's, SQL's and Make's queries still use the older names: `conditional`, `repeat` and
/// the like for a keyword, `float` for a number.
fn by_first_component(first: &str) -> Role {
    match first {
        "attribute" => Role::Attribute,
        "boolean" | "constant" | "float" | "number" => Role::Number,
        "character" | "escape" | "string" => Role::String,
        "comment" => Role::Comment,
        "conditional" | "exception" | "import" | "include" | "keyword" | "repeat"
        | "storageclass" | "tag" => Role::Keyword,
        "delimiter" | "punctuation" => Role::Punctuation,
        "function" => Role::Function,
        "module" | "namespace" | "type" => Role::Type,
        _ => Role::Plain,
    }
}

#[cfg(test)]
mod tests {
    use super::CaptureMeaning::{self, *};
    use crate::{Language, Role};

    fn meaning(name: &str, language: Language) -> CaptureMeaning {
        CaptureMeaning::of(name, language)
    }

    #[test]
    fn a_capture_takes_its_first_components_role_but_for_the_exceptions() {
        use Language::*;
        let cases = [
            ("keyword.function", Swift, Highlight(Role::Keyword)),
            ("constructor", Swift, Highlight(Role::Keyword)),
            ("variable.builtin", Swift, Highlight(Role::Keyword)),
            ("string.escape", Swift, Highlight(Role::String)),
            ("constant.builtin", Swift, Highlight(Role::Number)),
            ("punctuation.bracket", Swift, Highlight(Role::Punctuation)),
            ("variable.parameter", Swift, Highlight(Role::Plain)),
            ("operator", Swift, Highlight(Role::Plain)),
            ("character.special", Swift, Highlight(Role::Plain)),
            ("character", Zig, Highlight(Role::String)),
            ("spell", Swift, Nothing),
            ("error", Xml, Nothing),
            ("constructor", Python, Highlight(Role::Type)),
            ("constant", Html, Highlight(Role::Keyword)),
            ("constant", Svelte, Highlight(Role::Keyword)),
            ("constant", Rust, Highlight(Role::Number)),
            ("type.qualifier", Svelte, Highlight(Role::Keyword)),
        ];
        for (name, language, expected) in cases {
            assert_eq!(meaning(name, language), expected, "{name} in {language:?}");
        }
    }

    #[test]
    fn a_css_or_xml_property_is_an_attribute_where_a_javascript_one_stays_plain() {
        assert_eq!(
            meaning("property", Language::Css),
            Highlight(Role::Attribute)
        );
        assert_eq!(
            meaning("property", Language::Scss),
            Highlight(Role::Attribute)
        );
        assert_eq!(
            meaning("property", Language::Xml),
            Highlight(Role::Attribute)
        );
        assert_eq!(
            meaning("property", Language::JavaScript),
            Highlight(Role::Plain)
        );
    }

    #[test]
    fn the_older_names_some_grammars_use_take_their_roles() {
        let cases = [
            ("conditional", Role::Keyword),
            ("repeat", Role::Keyword),
            ("exception", Role::Keyword),
            ("include", Role::Keyword),
            ("storageclass", Role::Keyword),
            ("tag", Role::Keyword),
            ("float", Role::Number),
            ("namespace", Role::Type),
        ];
        for (name, role) in cases {
            assert_eq!(meaning(name, Language::Kotlin), Highlight(role), "{name}");
        }
    }

    #[test]
    fn a_diffs_added_removed_and_changed_lines_take_their_own_roles() {
        assert_eq!(meaning("diff.plus", Language::Diff), Highlight(Role::Added));
        assert_eq!(
            meaning("diff.minus", Language::Diff),
            Highlight(Role::Removed)
        );
        assert_eq!(
            meaning("diff.delta", Language::Diff),
            Highlight(Role::Changed)
        );
    }

    #[test]
    fn an_xml_markup_link_capture_is_a_string() {
        assert_eq!(
            meaning("markup.link", Language::Xml),
            Highlight(Role::String)
        );
    }

    #[test]
    fn an_interpolations_embedded_or_none_capture_is_a_hole_and_an_underscore_feeds_a_predicate() {
        assert_eq!(meaning("embedded", Language::Hcl), EmbeddedCode);
        assert_eq!(meaning("none", Language::Python), EmbeddedCode);
        assert_eq!(meaning("_name", Language::Kotlin), Nothing);
    }
}
