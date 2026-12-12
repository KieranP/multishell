//! The language of a `<script>` or `<style>` body, read from its element's attributes by name;
//! `None` where no grammar here fits.

use std::collections::HashMap;

use super::Markup;
use crate::Language;
use crate::bytes::is_html_whitespace;

/// HTML's JavaScript MIME type essences, with Babel's and JSX's, whose code the JavaScript
/// query here colours.
const JAVASCRIPT_TYPES: [&str; 19] = [
    "module",
    "application/ecmascript",
    "application/javascript",
    "application/x-ecmascript",
    "application/x-javascript",
    "text/babel",
    "text/ecmascript",
    "text/javascript",
    "text/javascript1.0",
    "text/javascript1.1",
    "text/javascript1.2",
    "text/javascript1.3",
    "text/javascript1.4",
    "text/javascript1.5",
    "text/jscript",
    "text/jsx",
    "text/livescript",
    "text/x-ecmascript",
    "text/x-javascript",
];

/// A type in neither list is a template or data no grammar here reads.
const JSON_TYPES: [&str; 4] = [
    "application/json",
    "application/ld+json",
    "importmap",
    "speculationrules",
];

fn script_by_lang(lang: &str) -> Option<Language> {
    match lang {
        "js" | "javascript" => Some(Language::JavaScript),
        "ts" | "typescript" => Some(Language::TypeScript),
        _ => None,
    }
}

/// Less and indented Sass have no grammar here, so they stay plain.
fn style_by_lang(lang: &str) -> Option<Language> {
    match lang {
        "css" | "postcss" => Some(Language::Css),
        "scss" => Some(Language::Scss),
        _ => None,
    }
}

pub(super) fn script_language(
    attributes: &HashMap<String, String>,
    host: Markup,
) -> Option<Language> {
    match host {
        Markup::Html => html_script(attributes),
        Markup::Svelte => svelte_script(attributes),
    }
}

pub(super) fn style_language(
    attributes: &HashMap<String, String>,
    host: Markup,
) -> Option<Language> {
    match host {
        Markup::Html => html_style(attributes),
        Markup::Svelte => svelte_style(attributes),
    }
}

/// Strict, as a browser reads it: a type rid of ASCII whitespace but whole, a `language` read as
/// `text/` and it, and `lang` a natural language.
fn html_script(attributes: &HashMap<String, String>) -> Option<Language> {
    let kind = match (attributes.get("type"), attributes.get("language")) {
        (Some(given), _) if given.is_empty() => return Some(Language::JavaScript),
        (Some(given), _) => trimmed_and_lowercased(given),
        (None, Some(language)) if !language.is_empty() => format!("text/{language}").to_lowercase(),
        (None, _) => return Some(Language::JavaScript),
    };
    known_script(&kind, &essence(&kind))
}

/// A style's type compared whole, spaces and all, as browsers compare it.
fn html_style(attributes: &HashMap<String, String>) -> Option<Language> {
    let kind = attributes
        .get("type")
        .map(|kind| kind.to_lowercase())
        .unwrap_or_default();
    is_css(&kind).then_some(Language::Css)
}

/// Lenient, as Svelte's compiler reads it: `lang` first, then the type, whose `text/…` stands
/// for a `lang`, then its essence; `language` is not read.
fn svelte_script(attributes: &HashMap<String, String>) -> Option<Language> {
    if let Some(lang) = svelte_lang(attributes) {
        return script_by_lang(lang);
    }
    let given = attributes.get("type").map_or("", String::as_str);
    let kind = essence(given);
    if kind.is_empty() {
        return Some(Language::JavaScript);
    }
    preprocessor_named_by(given)
        .and_then(script_by_lang)
        .or_else(|| known_script(&kind, &kind))
}

fn svelte_style(attributes: &HashMap<String, String>) -> Option<Language> {
    if let Some(lang) = svelte_lang(attributes) {
        return style_by_lang(lang);
    }
    let given = attributes.get("type").map_or("", String::as_str);
    preprocessor_named_by(given)
        .and_then(style_by_lang)
        .or_else(|| is_css(&essence(given)).then_some(Language::Css))
}

fn is_css(kind: &str) -> bool {
    matches!(kind, "" | "text/css")
}

/// JavaScript or JSON by type; `None` for a template or data no grammar here reads. A data
/// block never runs, so its type's parameters cost it nothing.
fn known_script(kind: &str, essence: &str) -> Option<Language> {
    if JAVASCRIPT_TYPES.contains(&kind) {
        Some(Language::JavaScript)
    } else if JSON_TYPES.contains(&essence) {
        Some(Language::Json)
    } else {
        None
    }
}

/// In the case written: Svelte's compiler and its preprocessors compare it exactly.
fn svelte_lang(attributes: &HashMap<String, String>) -> Option<&str> {
    attributes
        .get("lang")
        .map(String::as_str)
        .filter(|lang| !lang.is_empty())
}

/// svelte-preprocess 4 reads `text/scss` or `application/scss` as `lang="scss"`, in the case
/// written; a name it does not know is read as HTML reads it, `text/babel` too.
fn preprocessor_named_by(kind: &str) -> Option<&str> {
    kind.strip_prefix("text/")
        .or_else(|| kind.strip_prefix("application/"))
}

/// A type rid of its parameters and spaces, in any case: Svelte's reading of every type, and
/// HTML's of a JSON data block's.
fn essence(kind: &str) -> String {
    trimmed_and_lowercased(kind.split(';').next().unwrap_or(kind))
}

/// Rid of ASCII whitespace alone, as HTML trims, and in any case.
fn trimmed_and_lowercased(text: &str) -> String {
    text.trim_matches(|character: char| character.is_ascii() && is_html_whitespace(character as u8))
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::{script_language, style_language};
    use crate::Language::{self, *};
    use crate::injection::Markup;

    type Pairs = &'static [(&'static str, &'static str)];

    fn attributes(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    fn script(pairs: &[(&str, &str)], host: Markup) -> Option<Language> {
        script_language(&attributes(pairs), host)
    }

    fn style(pairs: &[(&str, &str)], host: Markup) -> Option<Language> {
        style_language(&attributes(pairs), host)
    }

    #[test]
    fn a_svelte_scripts_language_comes_from_its_lang_then_its_type() {
        let cases: [(Pairs, Language); 9] = [
            (&[], JavaScript),
            (&[("lang", "ts")], TypeScript),
            (&[("lang", "typescript")], TypeScript),
            (&[("type", "module")], JavaScript),
            (&[("type", "application/ld+json")], Json),
            (&[("type", "importmap")], Json),
            (&[("lang", "ts"), ("type", "module")], TypeScript),
            (&[("lang", "")], JavaScript),
            (&[("lang", ""), ("type", "application/json")], Json),
        ];
        for (pairs, language) in cases {
            assert_eq!(script(pairs, Markup::Svelte), Some(language), "{pairs:?}");
        }
    }

    #[test]
    fn an_html_scripts_lang_is_a_natural_language_and_ignored() {
        let cases: [(Pairs, Language); 3] = [
            (&[("lang", "en")], JavaScript),
            (&[("lang", "ts")], JavaScript),
            (&[("lang", "en"), ("type", "application/json")], Json),
        ];
        for (pairs, language) in cases {
            assert_eq!(script(pairs, Markup::Html), Some(language), "{pairs:?}");
        }
    }

    #[test]
    fn a_script_type_is_read_trimmed_in_any_case_for_every_javascript_name() {
        for kind in [
            " Module ",
            "TEXT/JavaScript",
            "text/babel",
            "text/jsx",
            "text/ecmascript",
            "application/ecmascript",
            "application/x-javascript",
            "text/x-javascript",
            "text/jscript",
            "text/livescript",
            "text/x-ecmascript",
            "application/x-ecmascript",
            "text/javascript1.0",
            "text/javascript1.5",
        ] {
            assert_eq!(
                script(&[("type", kind)], Markup::Html),
                Some(JavaScript),
                "{kind}"
            );
        }
    }

    #[test]
    fn a_json_data_blocks_type_is_read_without_its_parameters() {
        let ld_json = [("type", "application/ld+json; charset=utf-8")];

        assert_eq!(script(&ld_json, Markup::Html), Some(Json));
    }

    #[test]
    fn a_type_with_parameters_is_data_as_a_browser_reads_it() {
        assert_eq!(
            script(&[("type", "text/javascript; charset=utf-8")], Markup::Html),
            None
        );
        assert_eq!(
            style(&[("type", "text/css; charset=utf-8")], Markup::Html),
            None
        );
    }

    #[test]
    fn an_html_script_with_no_type_is_read_by_its_legacy_language() {
        let cases: [(Pairs, Option<Language>); 4] = [
            (&[("language", "vbscript")], None),
            (&[("language", "JavaScript1.2")], Some(JavaScript)),
            (&[("language", "javascript")], Some(JavaScript)),
            (
                &[("language", "vbscript"), ("type", "module")],
                Some(JavaScript),
            ),
        ];
        for (pairs, language) in cases {
            assert_eq!(script(pairs, Markup::Html), language, "{pairs:?}");
        }
    }

    #[test]
    fn a_script_in_a_language_with_no_grammar_here_has_none() {
        assert_eq!(script(&[("type", "text/x-template")], Markup::Svelte), None);
        assert_eq!(script(&[("lang", "coffee")], Markup::Svelte), None);
    }

    #[test]
    fn a_svelte_style_is_css_unless_it_names_another_language() {
        assert_eq!(style(&[], Markup::Svelte), Some(Css));
        assert_eq!(style(&[("lang", "postcss")], Markup::Svelte), Some(Css));
        assert_eq!(style(&[("type", "text/css")], Markup::Svelte), Some(Css));
        assert_eq!(style(&[("lang", "scss")], Markup::Svelte), Some(Scss));
        assert_eq!(style(&[("lang", "less")], Markup::Svelte), None);
        assert_eq!(style(&[("lang", "sass")], Markup::Svelte), None);
    }

    #[test]
    fn a_svelte_type_naming_a_preprocessor_acts_as_its_lang() {
        assert_eq!(
            script(&[("type", "text/typescript")], Markup::Svelte),
            Some(TypeScript)
        );
        assert_eq!(
            script(&[("type", "application/typescript")], Markup::Svelte),
            Some(TypeScript)
        );
        assert_eq!(style(&[("type", "text/scss")], Markup::Svelte), Some(Scss));
        assert_eq!(style(&[("type", "text/less")], Markup::Svelte), None);
    }

    #[test]
    fn a_svelte_type_names_a_preprocessor_only_when_written_whole() {
        assert_eq!(
            style(&[("type", "text/scss; charset=utf-8")], Markup::Svelte),
            None
        );
        assert_eq!(
            script(&[("type", "text/typescript ")], Markup::Svelte),
            None
        );
    }

    #[test]
    fn a_svelte_lang_or_type_names_its_preprocessor_in_exact_case() {
        assert_eq!(script(&[("lang", "TS")], Markup::Svelte), None);
        assert_eq!(script(&[("lang", "TypeScript")], Markup::Svelte), None);
        assert_eq!(style(&[("lang", "SCSS")], Markup::Svelte), None);
        assert_eq!(style(&[("type", "text/SCSS")], Markup::Svelte), None);
    }

    #[test]
    fn a_svelte_script_type_naming_no_lang_is_read_as_html_reads_it() {
        for kind in ["text/babel", "text/jsx", "text/ecmascript"] {
            assert_eq!(
                script(&[("type", kind)], Markup::Svelte),
                Some(JavaScript),
                "{kind}"
            );
        }
    }

    #[test]
    fn an_html_styles_lang_is_ignored() {
        assert_eq!(style(&[("lang", "en")], Markup::Html), Some(Css));
    }

    #[test]
    fn an_html_styles_type_is_matched_in_any_case() {
        assert_eq!(style(&[("type", "Text/CSS")], Markup::Html), Some(Css));
    }

    #[test]
    fn an_html_script_whose_type_is_only_spaces_is_data() {
        assert_eq!(script(&[("type", " ")], Markup::Html), None);
        assert_eq!(script(&[("type", "")], Markup::Html), Some(JavaScript));
    }

    #[test]
    fn an_html_scripts_legacy_language_is_compared_untrimmed() {
        assert_eq!(script(&[("language", "javascript ")], Markup::Html), None);
    }

    #[test]
    fn a_svelte_scripts_language_attribute_is_ignored() {
        assert_eq!(
            script(&[("language", "ts")], Markup::Svelte),
            Some(JavaScript)
        );
    }

    #[test]
    fn a_svelte_type_is_read_leniently() {
        for kind in ["text/css ", "text/css; charset=utf-8"] {
            assert_eq!(
                style(&[("type", kind)], Markup::Svelte),
                Some(Css),
                "{kind}"
            );
        }
        assert_eq!(
            script(
                &[("type", "text/javascript; charset=utf-8")],
                Markup::Svelte
            ),
            Some(JavaScript)
        );
    }

    #[test]
    fn a_styles_type_is_compared_untrimmed_as_a_browser_does() {
        assert_eq!(style(&[("type", " text/css ")], Markup::Html), None);
    }

    #[test]
    fn a_scripts_type_loses_only_ascii_whitespace() {
        assert_eq!(
            script(&[("type", "\ttext/javascript\n")], Markup::Html),
            Some(JavaScript)
        );
        assert_eq!(
            script(&[("type", "\u{A0}text/javascript")], Markup::Html),
            None
        );
    }
}
