use std::cell::LazyCell;
use std::collections::HashMap;
use std::ops::Range;

use tree_sitter::{Node, Tree};

use super::character_references::decoded_text;
use super::element_language::{script_language, style_language};
use super::{Injection, Injections, Markup, attributes, svelte};
use crate::Language;

const SCRIPTS_AND_STYLES: &str = "(script_element) @script (style_element) @style";

/// Each node a `{…}` expression sits in whole. An each's parameter and an await's head are
/// cut apart, and a shorthand attribute keeps its colour.
const SVELTE_EXPRESSION_PARENTS: [&str; 8] = [
    "expression",
    "if_start",
    "else_if_start",
    "key_start",
    "html_tag",
    "const_tag",
    "debug_tag",
    "render_tag",
];

const SVELTE_BLOCK_PATTERNS: &str = "
(attribute_name (expression_tag) (svelte_raw_text) @expression)
(each_start identifier: (svelte_raw_text) @expression)
(each_start parameter: (svelte_raw_text) @each_parameter)
(await_start (svelte_raw_text) @await_head)
(snippet_start) @snippet
(then_start (svelte_raw_text) @pattern)
(catch_start (svelte_raw_text) @pattern)";

pub(super) fn query(host: Markup) -> String {
    match host {
        Markup::Html => SCRIPTS_AND_STYLES.to_owned(),
        Markup::Svelte => {
            let expressions = SVELTE_EXPRESSION_PARENTS
                .map(|parent| format!("({parent} (svelte_raw_text) @expression)"))
                .join("\n");
            format!("{SCRIPTS_AND_STYLES}\n{expressions}{SVELTE_BLOCK_PATTERNS}")
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkupCapture {
    Script,
    Style,
    Snippet,
    AwaitHead,
    EachParameter,
    Expression,
    Pattern,
}

impl MarkupCapture {
    pub(super) fn named(capture: &str) -> Option<Self> {
        Some(match capture {
            "script" => Self::Script,
            "style" => Self::Style,
            "snippet" => Self::Snippet,
            "await_head" => Self::AwaitHead,
            "each_parameter" => Self::EachParameter,
            "expression" => Self::Expression,
            "pattern" => Self::Pattern,
            _ => return None,
        })
    }
}

/// The attributes HTML reads a body's language from, the only values decoded.
const LANGUAGE_ATTRIBUTES: [&str; 2] = ["type", "language"];

pub(super) fn injections<'tree>(
    found: impl Iterator<Item = (MarkupCapture, Node<'tree>)>,
    tree: &'tree Tree,
    text: &str,
    host: Markup,
    kept: Option<&[Range<usize>]>,
) -> Injections {
    let mut injections = Injections::default();
    let expression_language = LazyCell::new(|| svelte::expression_language(text));
    for (found, node) in found {
        match found {
            MarkupCapture::Script => injections.push(body(node, text, host, script_language)),
            MarkupCapture::Style => injections.push(body(node, text, host, style_language)),
            MarkupCapture::Snippet => {
                injections.push(svelte::snippet_signature(node, *expression_language))
            }
            MarkupCapture::AwaitHead => {
                injections.append(svelte::await_head(node, text, *expression_language))
            }
            MarkupCapture::EachParameter => {
                injections.append(svelte::each_parameter(node, text, *expression_language));
            }
            MarkupCapture::Expression => injections.push(Some(svelte::expression(
                node.byte_range(),
                *expression_language,
            ))),
            MarkupCapture::Pattern => injections.push(Some(svelte::pattern(
                node.byte_range(),
                *expression_language,
            ))),
        }
    }
    injections
        .injections
        .extend(attributes::injections(tree.root_node(), text, host, kept));
    injections
}

fn body(
    element: Node<'_>,
    text: &str,
    host: Markup,
    language: fn(&HashMap<String, String>, Markup) -> Option<Language>,
) -> Option<Injection> {
    let language = language(&attributes_of(element, text, host), host)?;
    let mut cursor = element.walk();
    let body = element
        .children(&mut cursor)
        .find(|child| child.kind() == "raw_text")?;
    let range = body.byte_range();
    (!range.is_empty()).then(|| Injection::new(range, language))
}

/// By name as the host looks it up, a bare attribute's value empty and a repeated name keeping
/// its first; how HTML and Svelte each read a name: docs/design/files/syntax-highlighting.md.
fn attributes_of(element: Node<'_>, text: &str, host: Markup) -> HashMap<String, String> {
    let mut found = HashMap::new();
    let mut cursor = element.walk();
    let Some(tag) = element
        .children(&mut cursor)
        .find(|child| child.kind() == "start_tag")
    else {
        return found;
    };
    let reads_as_a_browser = host == Markup::Html;
    let mut cursor = tag.walk();
    for attribute in tag
        .children(&mut cursor)
        .filter(|child| child.kind() == "attribute")
    {
        let mut attribute_cursor = attribute.walk();
        let Some(name_node) = attribute
            .children(&mut attribute_cursor)
            .find(|child| child.kind() == "attribute_name")
        else {
            continue;
        };
        let written = &text[name_node.byte_range()];
        let name = if reads_as_a_browser {
            written.to_lowercase()
        } else {
            written.to_owned()
        };
        if found.contains_key(&name) {
            continue;
        }
        let is_read = reads_as_a_browser || is_equals_sign_unspaced(attribute, name_node);
        let value = is_read
            .then(|| attribute_value(attribute))
            .flatten()
            .map_or("", |value| &text[value.byte_range()]);
        let decodes = reads_as_a_browser
            && LANGUAGE_ATTRIBUTES.contains(&name.as_str())
            && value.contains('&');
        let value = if decodes {
            decoded_text(value)
        } else {
            value.to_owned()
        };
        found.insert(name, value);
    }
    found
}

fn is_equals_sign_unspaced(attribute: Node<'_>, name: Node<'_>) -> bool {
    attribute_value_as_written(attribute)
        .is_some_and(|value| value.start_byte() == name.end_byte() + 1)
}

/// An `attribute`'s value as written, with its quotes where it has them.
fn attribute_value_as_written(attribute: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = attribute.walk();
    attribute
        .children(&mut cursor)
        .find(|child| matches!(child.kind(), "attribute_value" | "quoted_attribute_value"))
}

/// An `attribute`'s value: `lang=ts` holds it directly, `lang="ts"` inside its quotes.
pub(super) fn attribute_value(attribute: Node<'_>) -> Option<Node<'_>> {
    let written = attribute_value_as_written(attribute)?;
    if written.kind() != "quoted_attribute_value" {
        return Some(written);
    }
    let mut cursor = written.walk();
    written
        .children(&mut cursor)
        .find(|child| child.kind() == "attribute_value")
}

#[cfg(test)]
mod tests {
    use crate::Language::*;
    use crate::Role;
    use crate::highlighter::probe::role;

    #[test]
    fn a_svelte_scripts_lang_is_read_in_the_case_it_is_written() {
        let text = "<script LANG=\"ts\">interface A {}</script>";

        assert_ne!(role("interface", text, Svelte), Some(Role::Keyword));
    }

    #[test]
    fn an_html_scripts_type_is_read_in_any_case() {
        let text = "<script TYPE=\"text/x-template\">const a = 1;</script>";

        assert_eq!(
            role("const", text, Html).unwrap_or(Role::Plain),
            Role::Plain
        );
    }

    #[test]
    fn a_svelte_scripts_lang_with_space_around_its_equals_sign_is_no_lang() {
        for attribute in ["lang = \"ts\"", "lang =\"ts\"", "lang= \"ts\""] {
            let text = format!("<script {attribute}>let a: number</script>");

            assert_ne!(
                role("number", &text, Svelte),
                Some(Role::Type),
                "{attribute}"
            );
        }
    }

    #[test]
    fn an_html_scripts_type_with_space_around_its_equals_sign_is_read() {
        let text = "<script type = \"text/x-template\">let a = 1</script>";

        assert_ne!(role("let", text, Html), Some(Role::Keyword));
    }

    #[test]
    fn a_svelte_scripts_lang_is_read_undecoded_as_its_preprocessor_reads_it() {
        let text = "<script lang=\"t&#115;\">interface A {}</script>";

        assert_ne!(role("interface", text, Svelte), Some(Role::Keyword));
    }

    #[test]
    fn a_scripts_type_is_read_with_its_character_references_decoded() {
        let text = "<script type=\"text&#47;javascript\">const a = 1</script>";

        assert_eq!(role("const", text, Html), Some(Role::Keyword));
    }

    #[test]
    fn an_html_scripts_lang_is_its_natural_language_not_its_code() {
        let text = "<script lang=\"en\">const a = 1;</script>";

        assert_eq!(role("const", text, Html), Some(Role::Keyword));
    }

    #[test]
    fn a_repeated_attribute_is_read_as_its_first() {
        let text = "<script type=\"module\" type=\"text/x-template\">const a = 1;</script>";

        assert_eq!(role("const", text, Html), Some(Role::Keyword));
    }
}
