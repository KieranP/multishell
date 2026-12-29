//! A missing key reaches a screen as itself and an unused entry costs a
//! translator; keys are literals, so both are read off the source.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use fluent_syntax::ast;

/// One lookup written in the source: its key and the argument names it passes.
#[derive(Debug)]
pub(super) struct CallSite {
    pub(super) file: PathBuf,
    pub(super) key: String,
    pub(super) arguments: BTreeSet<String>,
}

/// Every message in a catalogue with the variables it reads.
pub(super) struct Entries {
    pub(super) variables: BTreeMap<String, BTreeSet<String>>,
    pub(super) blank: Vec<String>,
    pub(super) unparsed: Vec<String>,
}

pub(super) fn entries(source: &str) -> Entries {
    let resource = match fluent_syntax::parser::parse(source) {
        Ok(resource) => resource,
        Err((resource, _)) => resource,
    };
    let mut entries = Entries {
        variables: BTreeMap::new(),
        blank: Vec::new(),
        unparsed: Vec::new(),
    };
    for entry in resource.body {
        match entry {
            ast::Entry::Message(message) => {
                let key = message.id.name.to_owned();
                let mut variables = BTreeSet::new();
                match &message.value {
                    Some(pattern) => read_pattern(pattern, &mut variables),
                    None => entries.blank.push(key.clone()),
                }
                if message.value.as_ref().is_some_and(is_whitespace) {
                    entries.blank.push(key.clone());
                }
                entries.variables.insert(key, variables);
            }
            ast::Entry::Junk { content } => entries.unparsed.push(content.to_owned()),
            _ => {}
        }
    }
    entries
}

fn is_whitespace(pattern: &ast::Pattern<&str>) -> bool {
    pattern.elements.iter().all(|element| {
        matches!(element, ast::PatternElement::TextElement { value } if value.trim().is_empty())
    })
}

fn read_pattern(pattern: &ast::Pattern<&str>, variables: &mut BTreeSet<String>) {
    for element in &pattern.elements {
        if let ast::PatternElement::Placeable { expression } = element {
            read_expression(expression, variables);
        }
    }
}

fn read_expression(expression: &ast::Expression<&str>, variables: &mut BTreeSet<String>) {
    match expression {
        ast::Expression::Select { selector, variants } => {
            read_inline(selector, variables);
            for variant in variants {
                read_pattern(&variant.value, variables);
            }
        }
        ast::Expression::Inline(inline) => read_inline(inline, variables),
    }
}

fn read_inline(inline: &ast::InlineExpression<&str>, variables: &mut BTreeSet<String>) {
    match inline {
        ast::InlineExpression::VariableReference { id } => {
            variables.insert(id.name.to_owned());
        }
        ast::InlineExpression::Placeable { expression } => read_expression(expression, variables),
        ast::InlineExpression::FunctionReference { arguments, .. } => {
            for argument in &arguments.positional {
                read_inline(argument, variables);
            }
            for argument in &arguments.named {
                read_inline(&argument.value, variables);
            }
        }
        _ => {}
    }
}

/// Every `t!` call under `root`. The call start is built so this file holds none.
pub(super) fn call_sites(root: &Path) -> Vec<CallSite> {
    let mut sites = Vec::new();
    for file in rust_files(root) {
        let text = fs::read_to_string(&file).expect("a source file reads");
        sites.extend(sites_in(&file, &text));
    }
    sites
}

fn sites_in(file: &Path, text: &str) -> Vec<CallSite> {
    let call_start = concat!("t", "!(");
    let mut sites = Vec::new();
    for (start, _) in text.match_indices(call_start) {
        let before = &text[..start];
        let preceded_by_identifier = before
            .chars()
            .next_back()
            .is_some_and(|it| it.is_alphanumeric() || it == '_');
        let line_start = before.rfind('\n').map_or(0, |it| it + 1);
        let in_comment = before[line_start..].trim_start().starts_with("//");
        // rustfmt puts the key on a line of its own once the call is long.
        let Some(after) = text[start + call_start.len()..]
            .trim_start()
            .strip_prefix('"')
        else {
            continue;
        };
        if preceded_by_identifier || in_comment {
            continue;
        }
        let Some(end) = after.find('"') else { break };
        sites.push(CallSite {
            file: file.to_path_buf(),
            key: after[..end].to_owned(),
            arguments: argument_names(&after[end + 1..]),
        });
    }
    sites
}

const LABELLING_CALLS: [&str; 5] = [
    "aria_label",
    "child",
    "placeholder",
    "reads_as",
    "with_tooltip",
];

/// Words a view under `root` shows or speaks without asking the catalogue, each with its file.
pub(super) fn literal_labels(root: &Path) -> Vec<(PathBuf, String)> {
    let is_test = |file: &Path| {
        let named = file.file_stem().and_then(|it| it.to_str());
        named.is_some_and(|it| it.ends_with("tests"))
            || file.components().any(|it| it.as_os_str() == "tests")
    };
    let mut labels = Vec::new();
    for file in rust_files(root).into_iter().filter(|it| !is_test(it)) {
        let text = fs::read_to_string(&file).expect("a source file reads");
        let found = literal_labels_in(&text).into_iter();
        labels.extend(found.map(|label| (file.clone(), label)));
    }
    labels
}

/// What follows each call of `method` in `text`.
fn labelled_by<'text>(method: &str, text: &'text str) -> Vec<&'text str> {
    let call = format!(".{method}(");
    text.split(call.as_str()).skip(1).collect()
}

fn literal_labels_in(text: &str) -> Vec<String> {
    let drawn = text.split("#[cfg(test)]\nmod tests").next().unwrap_or(text);
    LABELLING_CALLS
        .iter()
        .flat_map(|call| labelled_by(call, drawn))
        .filter_map(|after| after.trim_start().strip_prefix('"')?.split('"').next())
        .filter(|literal| {
            literal
                .split("\\u{")
                .next()
                .unwrap_or("")
                .contains(char::is_alphabetic)
        })
        .map(str::to_owned)
        .collect()
}

/// The `name = value` pairs up to the call's closing parenthesis.
fn argument_names(after_key: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut argument = String::new();
    for character in after_key.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
            continue;
        }
        match character {
            '"' => in_string = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth > 0 => depth -= 1,
            ')' => {
                names.extend(argument_name(&argument));
                break;
            }
            ',' if depth == 0 => {
                names.extend(argument_name(&argument));
                argument.clear();
                continue;
            }
            _ => {}
        }
        if depth == 0 {
            argument.push(character);
        }
    }
    names
}

fn argument_name(argument: &str) -> Option<String> {
    let (name, _) = argument.split_once('=')?;
    let name = name.trim();
    (!name.is_empty() && name.chars().all(|it| it.is_alphanumeric() || it == '_'))
        .then(|| name.to_owned())
}

fn rust_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory).expect("a source folder reads") {
            let path = entry.expect("a source entry reads").path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|it| it == "rs") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_written_in_a_view_is_found_and_a_sign_or_a_tests_own_is_not() {
        let text = "div().child(\n    \"Save\",\n).child(\"\\u{25A0}\").aria_label(\"Close\")\n\
                    #[cfg(test)]\nmod tests { div().child(\"one\") }";
        assert_eq!(literal_labels_in(text), ["Close", "Save"]);
    }

    #[test]
    fn a_call_rustfmt_wrapped_after_its_parenthesis_is_read_with_its_arguments() {
        let text = concat!("let a = t", "!(\n    \"phrase\",\n    count = 2,\n);");
        let sites = sites_in(Path::new("a.rs"), text);
        assert_eq!(sites.len(), 1);
        assert_eq!(sites[0].key, "phrase");
        assert_eq!(sites[0].arguments, BTreeSet::from(["count".to_owned()]));
    }
}
