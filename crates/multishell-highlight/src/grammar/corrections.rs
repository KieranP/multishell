//! Patterns of ours read after a language's own queries: restatements of ones a later general
//! pattern overrides, and tokens a shipped query misses.

use crate::Language;

const CUSTOM_PROPERTIES: &str = r#"
((property_name) @variable (#match? @variable "^--"))
((plain_value) @variable (#match? @variable "^--"))
"#;

const SCSS_NAMES: &str = r#"
(mixin_statement name: (identifier) @function)
(function_statement name: (identifier) @function)
"#;

/// The grammar lexes `{:else if}` as one token, which the shipped `"else"` and `"if"` miss.
const SVELTE_ELSE_IF: &str = r#""else if" @keyword"#;

/// The shipped query colours a line's `+` or `-` as punctuation after colouring the line.
const DIFF_SIGNS: &str = r#"
(addition ["+" "++" "+++" "++++" ">"] @diff.plus)
(deletion ["-" "--" "---" "----" "<"] @diff.minus)
(change "!" @diff.delta)
(old_file "---" @diff.minus)
(new_file "+++" @diff.plus)
"#;

/// The grammar names a setting's value but its query leaves it plain.
const INI_VALUES: &str = "(setting_value) @string";

/// The shipped query colours an unquoted key as a constant; JSON colours every key as a string.
const JSON5_KEYS: &str = "(member name: (identifier) @string)";

pub(super) fn of(language: Language) -> &'static [&'static str] {
    match language {
        Language::Css => &[CUSTOM_PROPERTIES],
        Language::Scss => &[CUSTOM_PROPERTIES, SCSS_NAMES],
        Language::Svelte => &[SVELTE_ELSE_IF],
        Language::Diff => &[DIFF_SIGNS],
        Language::Ini => &[INI_VALUES],
        Language::Json5 => &[JSON5_KEYS],
        _ => &[],
    }
}

/// The runtime lets every match of an unknown predicate through. Zig's Lua patterns use no `%`
/// class, so each reads the same as a regular expression.
pub(super) fn rewritten(query: &str) -> String {
    query
        .replace("#not-lua-match?", "#not-match?")
        .replace("#lua-match?", "#match?")
}

#[cfg(test)]
mod tests {
    use crate::Language::*;
    use crate::Role;
    use crate::highlighter::probe::{role, role_in};

    #[test]
    fn an_scss_mixin_or_function_name_is_a_function() {
        let text = "@mixin big($a) { width: $a; }\n@function twice($n) { @return $n * 2; }";

        assert_eq!(role("big", text, Scss), Some(Role::Function));
        assert_eq!(role("twice", text, Scss), Some(Role::Function));
    }

    #[test]
    fn a_custom_property_is_a_variable_where_defined_and_where_used() {
        for language in [Css, Scss] {
            assert_eq!(
                role("--main", ":root { --main: red; }", language),
                Some(Role::Plain)
            );
            assert_eq!(
                role("--main", "p { color: var(--main); }", language),
                Some(Role::Plain)
            );
        }
    }

    #[test]
    fn a_svelte_else_if_is_a_keyword() {
        assert_eq!(
            role("else if", "{#if a}x{:else if b}y{/if}", Svelte),
            Some(Role::Keyword)
        );
    }

    #[test]
    fn a_custom_property_leaves_an_ordinary_property_an_attribute() {
        assert_eq!(
            role("color", ":root { --main: red; color: blue; }", Css),
            Some(Role::Attribute)
        );
    }

    #[test]
    fn a_diffs_added_and_removed_lines_take_their_roles_sign_included() {
        let text = "-old line\n+new line\n";

        assert_eq!(role("-old line", text, Diff), Some(Role::Removed));
        assert_eq!(role("+new line", text, Diff), Some(Role::Added));
        assert_eq!(role("-", text, Diff), Some(Role::Removed));
        assert_eq!(role("+", text, Diff), Some(Role::Added));
    }

    #[test]
    fn a_diffs_file_header_signs_take_the_removed_and_added_roles() {
        let text = "--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n+new\n";

        assert_eq!(role("---", text, Diff), Some(Role::Removed));
        assert_eq!(role("+++", text, Diff), Some(Role::Added));
    }

    #[test]
    fn an_ini_value_is_a_string_and_a_last_line_without_a_newline_still_colours() {
        let text = "[core]\nname = x\n# note\nlast = y";

        assert_eq!(role("core", text, Ini), Some(Role::Type));
        assert_eq!(role("x", text, Ini), Some(Role::String));
        assert_eq!(role("# note", text, Ini), Some(Role::Comment));
        assert_eq!(role("y", text, Ini), Some(Role::String));
    }

    #[test]
    fn a_json5_key_is_a_string_quoted_or_not_and_its_comments_and_trailing_comma_parse() {
        let text =
            "{\n  // c\n  bare: 'x',\n  \"quoted\": Infinity,\n  n: { m: null, },\n  last: 1,\n}\n";
        let spans = crate::highlighter::probe::spans(text, Json5);

        assert_eq!(role_in("// c", text, &spans), Some(Role::Comment));
        assert_eq!(role_in("bare", text, &spans), Some(Role::String));
        assert_eq!(role_in("\"quoted\"", text, &spans), Some(Role::String));
        assert_eq!(role_in("'x'", text, &spans), Some(Role::String));
        assert_eq!(role_in("null", text, &spans), Some(Role::Number));
        assert_eq!(role_in("last", text, &spans), Some(Role::String));
    }
}
