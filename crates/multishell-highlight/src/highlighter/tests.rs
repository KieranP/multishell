use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::Highlighter;
use super::probe::{role, role_in, role_of_last, spans};
use crate::Language::{self, *};
use crate::Role;
use crate::grammar::{Grammar, Grammars};

type Attempts = Arc<Mutex<HashMap<Language, usize>>>;

const SWIFT: &str = "// Says hello.\nfunc greet(name: String) -> String {\n  let count = 42\n  return \"hi \\(name)\"\n}";

fn grammars_failing(
    fails: impl Fn(Language, usize) -> bool + Send + Sync + 'static,
) -> (Grammars, Attempts) {
    let attempts = Attempts::default();
    let counted = Arc::clone(&attempts);
    let grammars = Grammars::compiling_with(move |language| {
        let attempt = {
            let mut attempts = counted.lock().expect("no compile panics");
            let attempt = attempts.entry(language).or_default();
            *attempt += 1;
            *attempt
        };
        if fails(language, attempt) {
            return None;
        }
        Grammar::compile(language).ok()
    });
    (grammars, attempts)
}

fn attempts_at(attempts: &Attempts, language: Language) -> usize {
    attempts
        .lock()
        .expect("no compile panics")
        .get(&language)
        .copied()
        .unwrap_or(0)
}

#[test]
fn a_grammar_that_fails_to_compile_is_tried_once_a_highlight() {
    let (grammars, attempts) = grammars_failing(|language, _| language == JavaScript);

    Highlighter::with_grammars(&grammars).highlight("{a}{b}{c}", Svelte);

    assert_eq!(attempts_at(&attempts, JavaScript), 1);
}

#[test]
fn a_grammar_that_failed_to_compile_is_tried_again_on_the_next_highlight() {
    let (grammars, _) = grammars_failing(|_, attempt| attempt == 1);

    Highlighter::with_grammars(&grammars).highlight(SWIFT, Swift);
    let spans = Highlighter::with_grammars(&grammars).highlight(SWIFT, Swift);

    assert_eq!(role_in("func", SWIFT, &spans), Some(Role::Keyword));
}

#[test]
fn an_injection_whose_grammar_fails_keeps_the_hosts_colour() {
    let (grammars, _) = grammars_failing(|language, _| language == JavaScript);
    let text = "<p onclick=\"go()\">x</p>";

    let spans = Highlighter::with_grammars(&grammars).highlight(text, Html);

    assert_eq!(role_in("go", text, &spans), Some(Role::String));
}

#[test]
fn a_kept_range_only_in_the_markdown_between_html_blocks_parses_no_html() {
    let (grammars, attempts) = grammars_failing(|_, _| false);
    let text = "<p>\n</p>\n\nProse row\n\n<div>\n</div>\n";
    let start = text.find("Prose row").expect("the prose is in the text");
    let prose = start..start + "Prose row".len();

    Highlighter::with_grammars(&grammars).highlight_within(text, Markdown, &[prose]);

    assert_eq!(attempts_at(&attempts, Html), 0);
}

fn within(text: &str, language: Language, reached: &str) -> Vec<crate::Span> {
    let start = text.find(reached).expect("the reached text is in the text");
    let reached = start..start + reached.len();
    Highlighter::new().highlight_within(text, language, &[reached])
}

#[test]
fn swift_keywords_types_strings_numbers_and_comments_take_their_roles() {
    let spans = spans(SWIFT, Swift);

    assert_eq!(role_in("func", SWIFT, &spans), Some(Role::Keyword));
    assert_eq!(role_in("String", SWIFT, &spans), Some(Role::Type));
    assert_eq!(role_in("42", SWIFT, &spans), Some(Role::Number));
    assert_eq!(
        role_in("// Says hello.", SWIFT, &spans),
        Some(Role::Comment)
    );
    assert_eq!(role_in("hi", SWIFT, &spans), Some(Role::String));
}

/// `(simple_identifier) @variable` comes first in Swift's query and the function's own name
/// pattern later.
#[test]
fn a_later_pattern_wins_over_an_earlier_one_on_the_same_range() {
    assert_eq!(role("greet", SWIFT, Swift), Some(Role::Function));
}

#[test]
fn an_injection_reaching_no_range_asked_for_is_not_parsed() {
    let text = "<script>var a</script>\n<script>let b</script>";
    let spans = within(text, Html, "b<");

    assert_ne!(role_in("var", text, &spans), Some(Role::Keyword));
    assert_eq!(role_in("let", text, &spans), Some(Role::Keyword));
}

#[test]
fn an_attribute_above_a_range_asked_for_in_the_same_tag_is_not_parsed() {
    let text = "<p onclick=\"go()\"\n  style=\"color: red\">x</p>";
    let spans = within(text, Html, "  style=\"color: red\">x</p>");

    assert_ne!(role_in("go", text, &spans), Some(Role::Function));
    assert_eq!(role_in("color", text, &spans), Some(Role::Attribute));
}

#[test]
fn a_host_capture_reaching_no_range_asked_for_is_not_queried() {
    let text = "let a = 1\nvar b = 2";
    let spans = within(text, Swift, "var b");

    assert_eq!(role_in("let", text, &spans), None);
    assert_eq!(role_in("var", text, &spans), Some(Role::Keyword));
}

#[test]
fn a_host_capture_opened_above_a_range_asked_for_still_colours_it() {
    let text = "/* a\nb */\nlet c";

    assert_eq!(
        role_in("b", text, &within(text, Swift, "b */")),
        Some(Role::Comment)
    );
}

#[test]
fn an_empty_list_of_ranges_asked_for_colours_nothing() {
    assert!(
        Highlighter::new()
            .highlight_within(SWIFT, Swift, &[])
            .is_empty()
    );
}

#[test]
fn a_greater_than_or_bare_ampersand_in_svelte_text_leaves_the_markup_and_style_after_it_highlighted()
 {
    let prose = "and many more words follow on this line, ".repeat(8);
    for words in [
        "Under \"P > A\", set",
        "Tom & Jerry",
        "Tom &1 Jerry",
        "Tom &# Jerry",
    ] {
        let text = format!(
            "<div>\n  <p>\n    Start a <a\n      href=\"https://example.com\"\n      \
             target=\"_blank\">token</a\n    >. {words} the\n    {prose}\n  </p>\n</div>\n\
             <section></section>\n\n<style>\n  p {{ margin: 0; }}\n</style>"
        );
        let spans = spans(&text, Svelte);

        assert_eq!(
            role_in("section", &text, &spans),
            Some(Role::Keyword),
            "{words}"
        );
        assert_eq!(
            role_in("margin", &text, &spans),
            Some(Role::Attribute),
            "{words}"
        );
    }
}

#[test]
fn a_range_counts_in_bytes_so_an_emoji_before_it_shifts_it_by_its_length() {
    let text = "let 🙂 = 1\nfunc f() {}";
    let start = text.find("func").expect("func is in the text");

    assert!(
        spans(text, Swift)
            .iter()
            .any(|span| span.role == Role::Keyword && span.range == (start..start + 4))
    );
}

#[test]
fn a_languages_latest_keywords_are_coloured() {
    for (language, text, word) in [
        (Java, "import module java.base;", "module"),
        (Python, "lazy import json\n", "lazy"),
        (Rust, "unsafe extern \"C\" { safe fn f(); }", "safe fn"),
        (Scss, "@use \"a\" with ($b: 1);", "with"),
        (TypeScript, "using file = open();", "using"),
    ] {
        let start = text.find(word).unwrap();

        assert!(
            spans(text, language)
                .iter()
                .any(|span| span.role == Role::Keyword && span.range.start == start),
            "{language:?} left {word} plain"
        );
    }
}

#[test]
fn c_sharps_words_are_keywords_inside_their_own_constructs_alone() {
    let text = "class A { bool F(int n) { int and = n; return n is > 1 and not 5; } }";
    let is_keyword = |start: usize| {
        spans(text, CSharp)
            .iter()
            .any(|span| span.role == Role::Keyword && span.range.start == start)
    };

    assert!(is_keyword(text.find("and not").unwrap()));
    assert!(is_keyword(text.find("not 5").unwrap()));
    assert!(!is_keyword(text.find("and = n").unwrap()));
}

const COLOURED_WORDS: [(Language, &str, &str); 34] = [
    (Bash, "if true; then echo hi; fi", "if"),
    (C, "int main(void) { return 0; }", "return"),
    (Cpp, "class A { public: int b; };", "class"),
    (CSharp, "public class A { }", "class"),
    (Css, "p { width: 10px; }", "10"),
    (Go, "package main\nfunc main() {}", "func"),
    (Html, "<div class=\"a\"></div>", "div"),
    (Java, "public class A { }", "class"),
    (JavaScript, "const a = () => <b>{1}</b>;", "const"),
    (Json, "{\"a\": true}", "true"),
    (Kotlin, "fun main() { val a = 1 }", "fun"),
    (Makefile, "all:\n\techo hi\n", "all"),
    (Markdown, "# Title\n\ntext", "Title"),
    (Php, "<?php function f() { return 1; }", "function"),
    (Python, "def f():\n    return 1", "def"),
    (Ruby, "def greet\n  puts 1\nend", "def"),
    (Rust, "fn main() { let x = 1; }", "fn"),
    (Scss, "@mixin m { width: 10px; }", "@mixin"),
    (Sql, "SELECT a FROM b;", "SELECT"),
    (Svelte, "{#each items as item}<li/>{/each}", "each"),
    (Toml, "[a]\nb = true", "true"),
    (Tsx, "const a: number = <b/>;", "const"),
    (TypeScript, "interface A { b: string }", "interface"),
    (Yaml, "a: true", "true"),
    (Zig, "const a = 1;", "const"),
    (Xml, "<svg width=\"1\"/>", "svg"),
    (Dockerfile, "FROM alpine\nRUN echo hi\n", "FROM"),
    (Diff, "--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n+new\n", "new"),
    (Ini, "[core]\nname = x\n", "core"),
    (GitAttributes, "*.png binary\n", "binary"),
    (
        Hcl,
        "resource \"aws_s3_bucket\" \"b\" {\n  count = 1\n}\n",
        "resource",
    ),
    (Fish, "function greet\n  echo hi\nend\n", "function"),
    (Json5, "{a: 1}", "1"),
    (Swift, "func f() {}", "func"),
];

#[test]
fn each_grammar_colours_a_word_of_its_language() {
    for (language, text, word) in COLOURED_WORDS {
        let start = text.find(word).expect("the word is in the text");

        assert!(
            spans(text, language)
                .iter()
                .any(|span| span.role != Role::Plain && span.range.contains(&start)),
            "{language:?} left {word} plain"
        );
    }
}

#[test]
fn every_language_has_a_word_it_must_colour() {
    for &language in Language::ALL {
        assert!(
            COLOURED_WORDS
                .iter()
                .any(|(listed, _, _)| *listed == language),
            "{language:?}"
        );
    }
}

#[test]
fn a_zig_name_in_lower_case_is_no_constant() {
    let text = "const value = compute(other);\nconst MAX_SIZE = 1;";
    let spans = spans(text, Zig);

    assert_ne!(role_in("other", text, &spans), Some(Role::Number));
    assert_eq!(role_in("MAX_SIZE", text, &spans), Some(Role::Number));
}

#[test]
fn a_ruby_local_variable_is_no_function() {
    let text = "def go\n  total = 1\n  puts total\nend\n";

    assert_ne!(role("total", text, Ruby), Some(Role::Function));
}

#[test]
fn a_bare_ruby_name_no_assignment_declares_is_a_method_call() {
    let text = "def go\n  helper\nend\n";

    assert_eq!(role("helper", text, Ruby), Some(Role::Function));
}

#[test]
fn a_javascript_local_named_for_a_built_in_is_no_built_in() {
    let declared = "const console = make();\nconsole.log(1);\n";
    let global = "console.log(1);\n";

    assert_ne!(
        role_of_last("console", declared, &spans(declared, JavaScript)),
        Some(Role::Keyword)
    );
    assert_eq!(role("console", global, JavaScript), Some(Role::Keyword));
}

#[test]
fn code_inside_a_string_interpolation_keeps_its_colours() {
    let script = "let s = `a ${f(1)} b`;";
    let python = "s = f\"{len(x) + 1}\"";
    let script_spans = spans(script, JavaScript);

    assert_eq!(role_in("f", script, &script_spans), Some(Role::Function));
    assert_eq!(role_in("1", script, &script_spans), Some(Role::Number));
    assert_eq!(role("len", python, Python), Some(Role::Function));
}

#[test]
fn a_kotlin_call_keeps_its_colour_where_the_query_marks_it_for_a_predicate_only() {
    let text = "val r = Regex(\"a\")\nval l = \"a\".toRegex()\n";
    let spans = spans(text, Kotlin);

    assert_eq!(role_in("Regex", text, &spans), Some(Role::Function));
    assert_eq!(role_in("toRegex", text, &spans), Some(Role::Function));
}

#[test]
fn an_svg_element_is_a_tag_its_attribute_name_an_attribute_and_its_value_a_string() {
    let text = "<?xml version=\"1.0\"?>\n<svg viewBox=\"0 0 8 8\"><path d=\"M0 0\"/></svg>\n";
    let spans = spans(text, Xml);

    assert_eq!(role_in("path", text, &spans), Some(Role::Keyword));
    assert_eq!(role_in("viewBox", text, &spans), Some(Role::Attribute));
    assert_eq!(role_in("0 0 8 8", text, &spans), Some(Role::String));
}

#[test]
fn a_tsconfigs_comments_are_comments_and_a_trailing_comma_leaves_the_rest_coloured() {
    let text = "{\n  // strict mode\n  \"compilerOptions\": { \"strict\": true, /* on */ \"lib\": \
                [\"dom\",], },\n  \"include\": [\"src\"],\n}";
    let spans = spans(text, Json);

    assert_eq!(role_in("// strict mode", text, &spans), Some(Role::Comment));
    assert_eq!(role_in("/* on */", text, &spans), Some(Role::Comment));
    assert_eq!(role_in("true", text, &spans), Some(Role::Number));
    assert_eq!(role_in("\"include\"", text, &spans), Some(Role::String));
    assert_eq!(role_in("\"src\"", text, &spans), Some(Role::String));
}

#[test]
fn an_hcl_block_type_is_a_type_a_call_a_function_and_an_interpolation_keeps_its_colours() {
    let text = "resource \"a\" \"b\" {\n  name = \"${var.prefix}-x\"\n  size = max(1, 2)\n}\n";
    let spans = spans(text, Hcl);

    assert_eq!(role_in("resource", text, &spans), Some(Role::Type));
    assert_eq!(role_in("var", text, &spans), Some(Role::Keyword));
    assert_eq!(role_in("-x", text, &spans), Some(Role::String));
    assert_eq!(role_in("max", text, &spans), Some(Role::Function));
    assert_eq!(role_in("1", text, &spans), Some(Role::Number));
}

#[test]
fn an_unquoted_hcl_block_label_is_no_type() {
    let text = "service web {\n  port = 80\n}\n";
    let spans = spans(text, Hcl);

    assert_eq!(role_in("service", text, &spans), Some(Role::Type));
    assert_ne!(role_in("web", text, &spans), Some(Role::Type));
}

#[test]
fn an_hcl_object_key_named_like_a_builtin_is_no_keyword_where_its_attribute_access_is() {
    let text = "tags = { path = \"x\", data = 1 }\nroot = path.module\n";
    let spans = spans(text, Hcl);

    assert_ne!(role_in("path", text, &spans), Some(Role::Keyword));
    assert_ne!(role_in("data", text, &spans), Some(Role::Keyword));
    assert_eq!(role_of_last("path", text, &spans), Some(Role::Keyword));
}

#[test]
fn an_hcl_builtin_inside_an_operation_is_a_keyword() {
    let text = "a = var.env == \"prod\" && !local.off\nb = count.index + 1\n";
    let spans = spans(text, Hcl);

    for builtin in ["var", "local", "count"] {
        assert_eq!(
            role_in(builtin, text, &spans),
            Some(Role::Keyword),
            "{builtin}"
        );
    }
}

#[test]
fn a_fish_command_is_a_function_and_its_keywords_and_strings_take_their_roles() {
    let text = "if test -n \"$name\"\n  set -l greeting 'hi'\nend\n";
    let spans = spans(text, Fish);

    assert_eq!(role_in("if", text, &spans), Some(Role::Keyword));
    assert_eq!(role_in("set", text, &spans), Some(Role::Function));
    assert_eq!(role_in("'hi'", text, &spans), Some(Role::String));
    assert_eq!(role_in("end", text, &spans), Some(Role::Keyword));
}

#[test]
fn an_xml_syntax_error_leaves_the_tags_and_attributes_around_it_coloured() {
    let text = "<root>\n  <a x=\"1\">one</a>\n  <b y=\"2\">two\n</root>\n";
    let spans = spans(text, Xml);

    assert_eq!(role_in("root", text, &spans), Some(Role::Keyword));
    assert_eq!(role_in("x", text, &spans), Some(Role::Attribute));
    assert_eq!(role_in("\"1\"", text, &spans), Some(Role::String));
    assert_eq!(role_in("y", text, &spans), Some(Role::Attribute));
    assert_eq!(role_in("\"2\"", text, &spans), Some(Role::String));
}

#[test]
fn a_terraform_directives_literal_text_stays_a_string() {
    let text = "a = <<EOT\n%{ for ip in ips ~}\nserver ${ip}\n%{ endfor ~}\nEOT\nb = \"%{ if on \
                }yes%{ endif }\"\n";
    let spans = spans(text, Hcl);

    assert_eq!(role_in("server", text, &spans), Some(Role::String));
    assert_eq!(role_in("yes", text, &spans), Some(Role::String));
    assert_eq!(role_in("for", text, &spans), Some(Role::Keyword));
    assert_eq!(role_in("endfor", text, &spans), Some(Role::Keyword));
}

#[test]
fn a_shell_variable_is_plain_inside_a_string_or_out() {
    for (language, text, variable) in [
        (Bash, "echo \"hi $name\"\n", "name"),
        (Bash, "echo $name\n", "name"),
        (Fish, "echo \"hi $name\"\n", "$name"),
        (Fish, "echo $name\n", "$name"),
        (Dockerfile, "FROM a\nWORKDIR $APP_HOME\n", "APP_HOME"),
        (
            Dockerfile,
            "FROM a\nENV PATH=\"$APP_HOME/bin\"\n",
            "APP_HOME",
        ),
    ] {
        assert_eq!(
            role(variable, text, language),
            Some(Role::Plain),
            "{language:?} {text:?}"
        );
    }
}

#[test]
fn a_context_diffs_changed_line_takes_the_changed_colour() {
    let text = "*** a\n--- b\n***************\n*** 1 ****\n! old\n--- 1 ----\n! new\n";
    let spans = spans(text, Diff);

    assert_eq!(role_in("! old", text, &spans), Some(Role::Changed));
    assert_eq!(role_in("! new", text, &spans), Some(Role::Changed));
    assert_eq!(role_in("!", text, &spans), Some(Role::Changed));
}

#[test]
fn a_format_patchs_message_is_no_removed_line_where_its_hunks_are() {
    let text = "From 0123456789abcdef0123456789abcdef01234567 Mon Sep 17 00:00:00 2001\nSubject: \
                [PATCH] Fix\n\n- Fix the parser\n---\n a.txt | 2 +-\n\ndiff --git a/a.txt \
                b/a.txt\nindex 1111111..2222222 100644\n--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 \
                @@\n-old line\n+new line\n";
    let spans = spans(text, Diff);

    assert_ne!(
        role_in("- Fix the parser", text, &spans),
        Some(Role::Removed)
    );
    assert_eq!(role_in("-old line", text, &spans), Some(Role::Removed));
    assert_eq!(role_in("+new line", text, &spans), Some(Role::Added));
}

#[test]
fn a_quilt_patchs_description_is_no_removed_line_where_its_hunks_are() {
    let text = "Fix the parser\n\n- handle CRLF\n--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-old \
                line\n+new line\n";
    let spans = spans(text, Diff);

    assert_ne!(role_in("- handle CRLF", text, &spans), Some(Role::Removed));
    assert_eq!(role_in("-old line", text, &spans), Some(Role::Removed));
    assert_eq!(role_in("+new line", text, &spans), Some(Role::Added));
}

#[test]
fn a_plist_doctypes_url_is_a_string_as_its_public_id_is() {
    let text = "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
                \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"/>\n";
    let spans = spans(text, Xml);

    assert_eq!(
        role_in("-//Apple//DTD PLIST 1.0//EN", text, &spans),
        Some(Role::String)
    );
    assert_eq!(
        role_in("http://www.apple.com", text, &spans),
        Some(Role::String)
    );
}

#[test]
fn a_svelte_file_of_two_thousand_nested_templates_highlights_without_overflowing_the_stack() {
    let nested = format!("{}{}", "`${".repeat(2_000), "}`".repeat(2_000));
    let text = format!("<p>{{{nested}}}</p>");

    assert!(!spans(&text, Svelte).is_empty());
}

#[test]
fn a_code_blocks_runs_count_from_the_start_of_its_code() {
    let code = "$a = 1;\necho $a;";
    let runs = Highlighter::new().code_block_runs(code, "php");
    let echo = code.find("echo").expect("echo is in the code");

    assert!(
        runs.iter()
            .any(|run| run.role == Role::Keyword && run.range == (echo..echo + 4))
    );
    assert!(
        runs.windows(2)
            .all(|pair| pair[0].range.end <= pair[1].range.start)
    );
}

#[test]
fn a_code_block_fenced_with_no_grammar_here_has_no_runs() {
    assert!(
        Highlighter::new()
            .code_block_runs("let a = 1", "text")
            .is_empty()
    );
}

#[test]
fn rusts_doc_comments_and_plain_comments_are_comments() {
    let text = "//! Fuzzy search.\n\n/// One score.\npub struct Score;\n// plain\n";
    let spans = spans(text, Rust);

    assert_eq!(
        role_in("//! Fuzzy search.", text, &spans),
        Some(Role::Comment)
    );
    assert_eq!(role_in("/// One score.", text, &spans), Some(Role::Comment));
    assert_eq!(role_in("// plain", text, &spans), Some(Role::Comment));
}
