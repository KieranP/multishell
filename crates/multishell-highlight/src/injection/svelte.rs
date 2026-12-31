use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;
use tree_sitter::Node;

use super::block_head::{await_head_parts, each_parameter_parts};
use super::{Injection, Injections};
use crate::Language;
use crate::ranges::shifted_by;

/// Svelte's compiler's `regex_lang_attribute`, its `(["'])?…\1` as three cases, as the regex
/// crate has no back reference. Linear-time, so no head of quoted attributes backtracks for ever.
static LANG_ATTRIBUTE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"<!--[\s\S]*?-->|<script\s+"#,
        r#"(?:[^>]*|(?:[^=>'"/]+=(?:"[^"]*"|'[^']*'|[^>\s]+)\s+)*)"#,
        r#"lang=(?:"([^"' >]+)"|'([^"' >]+)'|([^"' >]+))[^>]*>"#,
    ))
    .inspect_err(|error| log::error!("Svelte's lang pattern does not compile: {error}"))
    .ok()
});

/// As Svelte's compiler decides it for the whole file: TypeScript where the first `<script` its
/// regex matches, outside a comment, has exactly `ts`, so `a < b > (c)` is no call elsewhere.
pub(super) fn expression_language(text: &str) -> Language {
    let Some(lang_attribute) = LANG_ATTRIBUTE.as_ref() else {
        return Language::JavaScript;
    };
    let lang = lang_attribute.captures_iter(text).find_map(|found| {
        (1..=3)
            .find_map(|group| found.get(group))
            .map(|lang| lang.as_str())
    });
    if lang == Some("ts") {
        Language::TypeScript
    } else {
        Language::JavaScript
    }
}

/// In parentheses, which a statement cannot start with, so `{a: 1}` reads as an object rather
/// than a block holding a label.
pub(super) fn expression(range: Range<usize>, language: Language) -> Injection {
    Injection::new(range, language).wrapped_in("(", ")")
}

/// As an arrow function's parameters: `{ a = 1 }` is a pattern there, but in parentheses alone
/// it is an object literal that does not parse.
pub(super) fn pattern(range: Range<usize>, language: Language) -> Injection {
    Injection::new(range, language).wrapped_in("(", ") => 0")
}

/// `load() then value`, its keyword coloured itself since no grammar here has one.
pub(super) fn await_head(node: Node<'_>, text: &str, language: Language) -> Injections {
    let start = node.start_byte();
    let parts = await_head_parts(text.get(node.byte_range()).unwrap_or_default());
    Injections {
        injections: std::iter::once(expression(shifted_by(&parts.promise, start), language))
            .chain(
                parts
                    .pattern
                    .map(|range| pattern(shifted_by(&range, start), language)),
            )
            .collect(),
        keywords: parts
            .keyword
            .map(|range| shifted_by(&range, start))
            .into_iter()
            .collect(),
    }
}

/// `item, i (item.id)`, its key read apart so `i (…)` is no call.
pub(super) fn each_parameter(node: Node<'_>, text: &str, language: Language) -> Injections {
    let start = node.start_byte();
    let parts = each_parameter_parts(text.get(node.byte_range()).unwrap_or_default());
    Injections {
        injections: std::iter::once(pattern(shifted_by(&parts.pattern, start), language))
            .chain(
                parts
                    .key
                    .map(|range| expression(shifted_by(&range, start), language)),
            )
            .collect(),
        keywords: Vec::new(),
    }
}

/// `row(a: number)` read as a function's head, so its name and types colour.
pub(super) fn snippet_signature(snippet: Node<'_>, language: Language) -> Option<Injection> {
    let mut cursor = snippet.walk();
    let children: Vec<Node<'_>> = snippet.children(&mut cursor).collect();
    let name = children
        .iter()
        .find(|child| child.kind() == "snippet_name")?;
    let close = children.iter().rfind(|child| child.kind() == ")")?;
    Some(
        Injection::new(name.start_byte()..close.end_byte(), language)
            .wrapped_in("function ", " {}"),
    )
}

#[cfg(test)]
mod tests {
    use super::expression_language;
    use crate::Language::*;
    use crate::Role;
    use crate::grammar::Grammars;
    use crate::highlighter::probe::role;
    use crate::injection::Wrapped;
    use crate::injection::probe::{injections_within, line};

    #[test]
    fn a_svelte_expression_in_text_or_an_attribute_is_highlighted() {
        let text = "<p class={\"big\"}>{count + 2}</p>\n{#if count > 3}<b/>{/if}";

        assert_eq!(role("\"big\"", text, Svelte), Some(Role::String));
        assert_eq!(role("2", text, Svelte), Some(Role::Number));
        assert_eq!(role("3", text, Svelte), Some(Role::Number));
    }

    #[test]
    fn an_each_blocks_key_is_read_apart_from_its_index() {
        let text = "{#each rows as row, n (row.key || 7)}<li/>{/each}";

        assert_eq!(role("n", text, Svelte), Some(Role::Plain));
        assert_eq!(role("7", text, Svelte), Some(Role::Number));
    }

    #[test]
    fn a_then_named_inside_an_awaits_promise_is_not_its_keyword() {
        let text = "{#await ready ? then : other}{/await}";

        assert_eq!(role("then", text, Svelte), Some(Role::Plain));
    }

    #[test]
    fn an_await_blocks_then_or_catch_is_a_keyword_between_the_promise_and_its_name() {
        let then = "{#await load() then value}{value}{/await}";
        let failure = "{#await load() catch err}{err}{/await}";

        assert_eq!(role("then", then, Svelte), Some(Role::Keyword));
        assert_eq!(role("load", then, Svelte), Some(Role::Function));
        assert_eq!(role("catch", failure, Svelte), Some(Role::Keyword));
    }

    #[test]
    fn a_svelte_expression_is_javascript_unless_sveltes_lang_regex_finds_ts() {
        for script in [
            "",
            "<script>let a, b, c;</script>\n",
            "<script lang=\"typescript\"></script>",
            "<script lang = \"ts\"></script>",
            "<SCRIPT lang=\"ts\"></SCRIPT>",
            "<!-- <script lang=\"ts\"></script> -->",
        ] {
            let text = format!("{{a < b > (c)}}\n{script}");

            assert_ne!(role("a", &text, Svelte), Some(Role::Function), "{script}");
            assert_ne!(role("b", &text, Svelte), Some(Role::Type), "{script}");
        }
    }

    #[test]
    fn a_svelte_expression_is_typescript_where_sveltes_lang_regex_finds_ts() {
        for script in [
            "<script lang=\"ts x\"></script>\n<script lang=\"ts\"></script>",
            "<script data-lang=\"ts\"></script>",
            "<script x=\">\" a=\"b lang=ts\" c></script>",
        ] {
            let text = format!("{{a < b > (c)}}\n{script}");

            assert_eq!(role("b", &text, Svelte), Some(Role::Type), "{script}");
        }
    }

    #[test]
    fn a_svelte_expression_is_typescript_where_the_first_lang_the_regex_finds_is_ts() {
        let text = "<script module>let f;</script>\n<script lang=\"ts\"></script>\n{a < b > (c)}";

        assert_eq!(role("b", text, Svelte), Some(Role::Type));
    }

    #[test]
    fn a_svelte_expression_is_javascript_where_the_first_lang_the_regex_finds_is_not_ts() {
        let text =
            "{a < b > (c)}\n<script module lang=\"js\"></script>\n<script lang=\"ts\"></script>";

        assert_ne!(role("b", text, Svelte), Some(Role::Type));
    }

    #[test]
    fn a_snippets_name_and_parameter_types_are_highlighted() {
        let text = "<script lang=\"ts\"></script>{#snippet row(a: number)}<td/>{/snippet}";

        assert_eq!(role("row", text, Svelte), Some(Role::Function));
        assert_eq!(role("number", text, Svelte), Some(Role::Type));
    }

    #[test]
    fn an_awaits_then_right_after_the_promise_is_its_keyword() {
        let text = "{#await f()then v}{v}{/await}";

        assert_eq!(role("then", text, Svelte), Some(Role::Keyword));
    }

    #[test]
    fn a_svelte_expression_in_braces_is_an_object_not_a_block() {
        let text = "<Item props={{class: \"x\"}} />";

        assert_eq!(role("class", text, Svelte), Some(Role::Plain));
    }

    #[test]
    fn a_shorthand_attribute_keeps_its_attribute_colour() {
        assert_eq!(
            role("value", "<input {value}>", Svelte),
            Some(Role::Attribute)
        );
    }

    #[test]
    fn a_script_tag_with_each_attribute_on_an_indented_line_is_read_without_backtracking_for_ever()
    {
        let attributes: String = (0..30)
            .map(|index| format!("\n    a{index}=\"v\""))
            .collect();
        let text = format!("<script{attributes}\n></script>\n<script lang=\"ts\"></script>");

        assert_eq!(expression_language(&text), TypeScript);
    }

    #[test]
    fn a_svelte_expression_in_a_kept_range_takes_the_lang_of_a_script_outside_it() {
        let text = "<script lang=\"ts\"></script>\n{f<Row>(c)}";

        let found = injections_within(text, Svelte, Some(&[line(text, 1)]));

        assert_eq!(
            found.iter().map(|found| found.language).collect::<Vec<_>>(),
            [TypeScript]
        );
    }

    #[test]
    fn a_blocks_destructured_pattern_with_a_default_parses_without_error() {
        for text in [
            "{#each items as { id, qty = 1 }, i (id)}<li/>{/each}",
            "{#each pairs as [a, b = 2]}<li/>{/each}",
            "{#await p then { data = [] }}{/await}",
            "{#await p}{:then { data = [] }}{/await}",
            "{#await p}{:catch { message = \"\" }}{/await}",
        ] {
            let injections = crate::injection::probe::injections(text, Svelte);

            assert!(!injections.is_empty(), "{text}");
            for injection in injections {
                let grammar = Grammars::shared()
                    .get(injection.language)
                    .expect("every grammar compiles");
                let mut parser = tree_sitter::Parser::new();
                parser
                    .set_language(&grammar.tree_sitter_language)
                    .expect("every grammar's ABI is one the runtime reads");
                let parsed =
                    Wrapped::parse(&text[injection.range.clone()], &injection, &mut parser)
                        .expect("a parse with no timeout finishes");
                assert!(!parsed.tree.root_node().has_error(), "{}", parsed.text);
            }
        }
    }
}
