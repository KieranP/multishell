use crate::Language::{self, *};
use crate::Role;
use crate::highlighter::probe::{role, role_at_offset, role_in, spans};
use crate::injection::probe::{injections, injections_within, languages, line, range_of};

#[test]
fn a_fenced_code_block_is_highlighted_in_the_language_it_names() {
    let text = "# Setup\n\n```swift\nlet a = 1\n```\n";

    assert_eq!(role("let", text, Markdown), Some(Role::Keyword));
    assert_eq!(role("1", text, Markdown), Some(Role::Number));
}

#[test]
fn a_fence_names_its_language_by_name_or_extension_in_any_case() {
    let cases: [(&str, &str, &str, Language); 8] = [
        ("sh", "if true; then echo; fi", "if", Bash),
        ("shell", "if true; then echo; fi", "if", Bash),
        ("ts", "interface A {}", "interface", TypeScript),
        ("PY", "def f(): pass", "def", Python),
        ("rb", "def f; end", "def", Ruby),
        ("golang", "func main() {}", "func", Go),
        ("c#", "class A {}", "class", CSharp),
        ("yml", "a: true", "true", Yaml),
    ];
    for (name, code, word, language) in cases {
        let text = format!("```{name}\n{code}\n```");

        assert_eq!(languages(&text, Markdown), [language], "{name}");
        assert_ne!(
            role(word, &text, Markdown).unwrap_or(Role::Plain),
            Role::Plain,
            "{name}"
        );
    }
}

#[test]
fn a_fence_reads_only_the_first_word_of_its_info_string() {
    let text = "~~~js title=\"a.js\"\nconst a = 1\n~~~";

    assert_eq!(languages(text, Markdown), [JavaScript]);
    assert_eq!(role("const", text, Markdown), Some(Role::Keyword));
}

#[test]
fn a_fence_with_no_language_or_an_unknown_one_is_not_injected() {
    let text = "```\nlet a = 1\n```\n\n```text\nlet b = 2\n```\n";

    assert!(injections(text, Markdown).is_empty());
}

#[test]
fn a_fence_with_an_empty_body_is_not_injected() {
    for text in [
        "```swift\n```\n",
        "```swift\n```",
        "> ```py\n> ",
        "- ```py\n  ",
    ] {
        assert!(injections(text, Markdown).is_empty(), "{text:?}");
    }
}

#[test]
fn a_markdown_fence_is_not_injected_so_nested_fences_never_recurse() {
    let text = "```md\n# Title\n```\n\n```markdown\n```md\n```";

    assert!(injections(text, Markdown).is_empty());
}

#[test]
fn a_thousand_nested_markdown_fences_highlight_without_overflowing_the_stack() {
    let text = "```md\n".repeat(1_000);

    assert!(!spans(&text, Markdown).is_empty());
}

#[test]
fn a_fence_in_a_block_quote_is_highlighted_in_its_language() {
    let text = "> ```python\n> def f():\n>     return 1\n> ```";
    let spans = spans(text, Markdown);

    assert_eq!(role_in("def", text, &spans), Some(Role::Keyword));
    assert_eq!(role_in("return", text, &spans), Some(Role::Keyword));
}

#[test]
fn every_line_of_a_fence_in_a_quote_or_list_is_indented_alike() {
    for text in [
        "> ```yaml\n> name: a\n> on: push\n> enabled: true\n> ```\n",
        "1. Add\n\n   ```yaml\n   name: a\n   on: push\n   enabled: true\n   ```\n",
    ] {
        assert_eq!(role("true", text, Markdown), Some(Role::Number), "{text:?}");
    }
}

#[test]
fn a_fence_in_a_list_item_highlights_python_at_its_top_level() {
    let text = "- a\n\n  ```python\n  x = 1\n  def f():\n      return 1\n  ```\n";
    let spans = spans(text, Markdown);

    assert_eq!(role_in("def", text, &spans), Some(Role::Keyword));
    assert_eq!(role_in("return", text, &spans), Some(Role::Keyword));
}

#[test]
fn an_unquoted_fence_with_a_blank_line_blanks_nothing() {
    let found = injections("```py\n\nx = 1\n```\n", Markdown);

    assert_eq!(
        found
            .iter()
            .map(|found| found.line_markers.len())
            .collect::<Vec<_>>(),
        [0]
    );
}

#[test]
fn a_quoted_fences_markers_keep_the_quotes_colour() {
    let text = "> ```python\n> def f():\n>     return 1\n> ```\n";
    let spans = spans(text, Markdown);

    for marker in [">     return", "> def"] {
        let offset = text.find(marker).expect("the marker is in the text");
        assert_eq!(
            role_at_offset(offset, &spans),
            Some(Role::Punctuation),
            "{marker}"
        );
    }
}

#[test]
fn a_svelte_fence_is_given_its_grammar_as_a_svelte_file_is() {
    let prose = "and many more words follow on this line, ".repeat(8);
    let text = format!(
        "```svelte\n<div>\n  <p>\n    Start a <a\n      href=\"https://example.com\"\n      \
         target=\"_blank\">token</a\n    >. Under \"P > A\", set the\n    {prose}\n  </p>\n\
         </div>\n<section></section>\n\n<style>\n  p {{ margin: 0; }}\n</style>\n```\n"
    );
    let spans = spans(&text, Markdown);

    assert_eq!(role_in("section", &text, &spans), Some(Role::Keyword));
    assert_eq!(role_in("margin", &text, &spans), Some(Role::Attribute));
}

#[test]
fn a_php_fence_without_an_opening_tag_is_read_as_php() {
    let text = "```php\n$a = 1;\necho $a;\n```\n";

    assert_eq!(role("echo", text, Markdown), Some(Role::Keyword));
}

#[test]
fn a_php_fence_with_its_own_opening_tag_is_given_no_second() {
    let text = "```php\n<?php echo 1;\n```\n";
    let found = injections(text, Markdown);

    assert_eq!(
        found.iter().map(|found| found.prefix).collect::<Vec<_>>(),
        [""]
    );
    assert_eq!(role("echo", text, Markdown), Some(Role::Keyword));
}

#[test]
fn a_fence_run_followed_by_text_on_the_last_line_stays_code() {
    let text = "```sh\necho hi\n```>";
    let found = injections(text, Markdown);
    let after_info = text.find("echo").expect("the body is in the text");
    let body = after_info..text.len();

    assert_eq!(
        found
            .iter()
            .map(|found| found.range.clone())
            .collect::<Vec<_>>(),
        [body]
    );
}

#[test]
fn a_closing_fence_at_the_end_of_the_file_is_not_read_as_code() {
    let text = "```swift\nlet a = 1\n```";

    assert_eq!(ranges(text), [range_of(text, "let a = 1\n")]);
}

#[test]
fn a_quoted_closing_fence_at_the_end_of_the_file_is_not_read_as_code() {
    let text = "> ```swift\n> let a = 1\n> ```";

    assert_eq!(ranges(text), [range_of(text, "> let a = 1\n> ")]);
}

#[test]
fn a_shorter_run_at_the_end_of_an_unclosed_fence_stays_code() {
    let text = "````sh\necho\n```";

    assert_eq!(ranges(text), [range_of(text, "echo\n```")]);
}

#[test]
fn only_the_fences_reaching_a_kept_range_are_found() {
    let text = "```js\nvar a\n```\n\n```js\nlet b\n```";

    let found = injections_within(text, Markdown, Some(&[line(text, 5)]));

    assert_eq!(
        found
            .iter()
            .map(|found| found.range.clone())
            .collect::<Vec<_>>(),
        [range_of(text, "let b\n")]
    );
}

fn ranges(text: &str) -> Vec<std::ops::Range<usize>> {
    injections(text, Markdown)
        .into_iter()
        .map(|found| found.range)
        .collect()
}
