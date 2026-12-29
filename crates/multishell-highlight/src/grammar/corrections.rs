//! Patterns of ours read after a language's own queries: restatements of ones a later general
//! pattern overrides, and tokens a shipped query misses.

use crate::Language;

const CUSTOM_PROPERTIES: &str = r#"
((property_name) @variable (#match? @variable "^--"))
((plain_value) @variable (#match? @variable "^--"))
"#;

/// The shipped query names only three marks as punctuation.
const SCSS_PUNCTUATION: &str = r##"["." "::" ";" "#{" "{" "}" "(" ")"] @punctuation"##;

const SCSS_NAMES: &str = r#"
(mixin_statement name: (identifier) @function)
(function_statement name: (identifier) @function)
"#;

/// The grammar lexes `{:else if}` as one token, which the shipped `"else"` and `"if"` miss.
const SVELTE_ELSE_IF: &str = r#""else if" @keyword"#;

const SVELTE_ATTACH: &str = r#""attach" @keyword"#;

/// The grammar reads `except*` as one token, which the shipped `"except"` misses.
const PYTHON_EXCEPT_GROUP: &str = r#""except*" @keyword"#;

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

/// The shipped query colours an all-capitals name as a type, a call's arguments as functions and
/// `orelse` and `catch` as operators, and leaves the rest of these plain, `resume` among them.
const ZIG_NAMES: &str = r#"
(call_expression "(" (identifier) @variable)
(call_expression "(" (access_expression field: (identifier) @variable.member))
(call_expression "(" (identifier) @type (#match? @type "^[A-Z]"))
((identifier) @constant (#match? @constant "^[A-Z][A-Z_0-9]+$"))
(inferred_superset (identifier) @constant)
(call_expression . (inferred_superset (identifier) @function))
(call_expression . (identifier) @function)
(call_expression . (access_expression field: (identifier) @function))
(function_declaration name: (identifier) @function)
(extern_function_declaration name: (identifier) @function)
(function_type name: (identifier) @function)
(unreachable_literal) @constant.builtin
(_ name: (identifier) @type value: [(struct_type) (packed_struct_type) (enum_type) (union_type) (opaque_type)])
(_ name: (identifier) @module
  value: (builtin_function (builtin_identifier) @keyword.import)
  (#any-of? @keyword.import "@import" "@cImport"))
["orelse" "catch" "resume"] @keyword
"#;

const DOCKERFILE_HEREDOC_MARKS: &str = "[(heredoc_marker) (heredoc_end)] @keyword";

/// The shipped query colours only an all-capitals variable, so any other keeps its string's colour.
const DOCKERFILE_VARIABLES: &str = "(expansion) @none";

pub(super) fn of(language: Language) -> &'static [&'static str] {
    match language {
        Language::Css => &[CUSTOM_PROPERTIES],
        Language::Scss => &[CUSTOM_PROPERTIES, SCSS_PUNCTUATION, SCSS_NAMES],
        Language::Svelte => &[SVELTE_ELSE_IF, SVELTE_ATTACH],
        Language::Python => &[PYTHON_EXCEPT_GROUP],
        Language::Diff => &[DIFF_SIGNS],
        Language::Ini => &[INI_VALUES],
        Language::Json5 => &[JSON5_KEYS],
        Language::Zig => &[ZIG_NAMES],
        Language::Dockerfile => &[DOCKERFILE_HEREDOC_MARKS, DOCKERFILE_VARIABLES],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use crate::Language::*;
    use crate::Role;
    use crate::highlighter::probe::{role, role_in, role_of_last, spans};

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
        let spans = spans(text, Json5);

        assert_eq!(role_in("// c", text, &spans), Some(Role::Comment));
        assert_eq!(role_in("bare", text, &spans), Some(Role::String));
        assert_eq!(role_in("\"quoted\"", text, &spans), Some(Role::String));
        assert_eq!(role_in("'x'", text, &spans), Some(Role::String));
        assert_eq!(role_in("null", text, &spans), Some(Role::Number));
        assert_eq!(role_in("last", text, &spans), Some(Role::String));
    }

    #[test]
    fn a_zig_enum_value_is_a_constant_and_an_imported_name_a_type() {
        let text = "const std = @import(\"std\");\nconst hue: Hue = .red;\nconst at = .{ .x = 1 };";

        assert_eq!(role("std", text, Zig), Some(Role::Type));
        assert_eq!(role("red", text, Zig), Some(Role::Number));
        assert_eq!(role("x", text, Zig), Some(Role::Plain));
    }

    #[test]
    fn zigs_orelse_and_catch_are_keywords() {
        let text = "const a = b orelse c catch d;";

        assert_eq!(role("orelse", text, Zig), Some(Role::Keyword));
        assert_eq!(role("catch", text, Zig), Some(Role::Keyword));
    }

    #[test]
    fn a_zig_calls_arguments_take_no_colour_from_the_call_and_its_name_does() {
        let text = "const n = list.append(alloc, item.size, Hue, MAX_SIZE);\nconst m = add(n, 2);";

        assert_eq!(role("append", text, Zig), Some(Role::Function));
        assert_eq!(role("add", text, Zig), Some(Role::Function));
        assert_eq!(role("alloc", text, Zig), Some(Role::Plain));
        assert_eq!(role("size", text, Zig), Some(Role::Plain));
        assert_eq!(role("Hue", text, Zig), Some(Role::Type));
        assert_eq!(role("MAX_SIZE", text, Zig), Some(Role::Number));
    }

    #[test]
    fn a_zig_function_named_after_a_dot_or_in_capitals_is_a_function() {
        let text = "fn GET() void {\n  const y: T = .init(alloc);\n}\n\
                    extern \"c\" fn SHA256(n: usize) void;";

        assert_eq!(role("GET", text, Zig), Some(Role::Function));
        assert_eq!(role("SHA256", text, Zig), Some(Role::Function));
        assert_eq!(role("init", text, Zig), Some(Role::Function));
    }

    #[test]
    fn zigs_resume_is_a_keyword_as_suspend_is() {
        let text = "fn f() void { suspend {} resume frame; }";

        assert_eq!(role("suspend", text, Zig), Some(Role::Keyword));
        assert_eq!(role("resume", text, Zig), Some(Role::Keyword));
    }

    #[test]
    fn zigs_unreachable_is_a_constant() {
        let text = "const a = b orelse unreachable;";

        assert_eq!(role("unreachable", text, Zig), Some(Role::Number));
    }

    #[test]
    fn scss_punctuation_takes_the_colour_it_has_in_css() {
        let text = ".a::before { color: rgb(1, 2, 3); }";
        for mark in [".", "::", "{", "}", "(", ")", ";", ",", ": "] {
            let mark = mark.trim();
            assert_eq!(role(mark, text, Css), Some(Role::Punctuation), "{mark}");
            assert_eq!(role(mark, text, Scss), Some(Role::Punctuation), "{mark}");
        }
    }

    #[test]
    fn scss_colours_both_ends_of_an_interpolation() {
        let text = ".a-#{$n} b";

        assert_eq!(role("#{", text, Scss), Some(Role::Punctuation));
        assert_eq!(role("}", text, Scss), Some(Role::Punctuation));
    }

    #[test]
    fn a_python_exception_group_clause_is_a_keyword() {
        let text = "try:\n    a()\nexcept* ValueError:\n    b()\n";

        assert_eq!(role("except*", text, Python), Some(Role::Keyword));
    }

    #[test]
    fn a_svelte_attachment_is_a_keyword_over_code_and_a_spread_stays_an_attribute() {
        let text = "<div {@attach tooltip(true)} {...rest}></div>";

        assert_eq!(role("attach", text, Svelte), Some(Role::Keyword));
        assert_eq!(role("tooltip", text, Svelte), Some(Role::Function));
        assert_eq!(role("true", text, Svelte), Some(Role::Number));
        assert_eq!(role("rest", text, Svelte), Some(Role::Attribute));
    }

    #[test]
    fn a_lower_case_dockerfile_variable_is_a_hole_in_the_string_round_it() {
        let text = "FROM a\nENV P=\"lib:${path}/bin\"\n";

        assert_eq!(role("path", text, Dockerfile), None);
        assert_eq!(role("lib:", text, Dockerfile), Some(Role::String));
        assert_eq!(role("{", text, Dockerfile), Some(Role::Punctuation));
        assert_eq!(role("}", text, Dockerfile), Some(Role::Punctuation));
        assert_eq!(role("/bin", text, Dockerfile), Some(Role::String));
    }

    #[test]
    fn a_dockerfiles_heredoc_marks_are_keywords() {
        let text = "FROM a\nRUN <<DONE\necho hi\nDONE\n";

        let spans = spans(text, Dockerfile);

        assert_eq!(role_in("DONE", text, &spans), Some(Role::Keyword));
        assert_eq!(role_of_last("DONE", text, &spans), Some(Role::Keyword));
    }
}
