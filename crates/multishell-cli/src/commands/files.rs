//! `files`: the Files panel's list, its filter and folders, and a search.

use multishell_daemon::TextSearchQuery;
use multishell_daemon::control::ControlRequest;

use super::FILES;
use crate::Environment;
use crate::arguments::{no_options, positionals};
use crate::command_options::CommandOptions;
use crate::control::{ask, ask_without_timeout};
use crate::usage_error::{Outcome, UsageError};

pub(super) fn run_files(arguments: &[String], environment: &Environment) -> Outcome {
    let subcommand = arguments.first().map(String::as_str);
    let (words, option_words) = positionals(arguments.get(1..).unwrap_or_default());
    if subcommand == Some("search") {
        let [text] = words.as_slice() else {
            return Err(search_needs_text().into());
        };
        if text.is_empty() {
            return Err(search_needs_text().into());
        }
        let query = search_query(text, &option_words)?;
        return ask_without_timeout(&ControlRequest::SearchFiles { query }, environment);
    }
    no_options(&option_words, FILES)?;
    let request = match (subcommand, words.as_slice()) {
        (Some("list"), []) => ControlRequest::ListFiles {},
        (Some("filter"), [] | [_]) => ControlRequest::FilterFiles {
            text: words.first().cloned().unwrap_or_default(),
        },
        (Some(verb @ ("expand" | "collapse")), [path]) => ControlRequest::SetFilesFolderExpanded {
            path: path.clone(),
            expanded: verb == "expand",
        },
        _ => {
            return Err(UsageError::new(
                "files needs: list, filter [TEXT], expand PATH, collapse PATH or search TEXT",
                FILES,
            )
            .into());
        }
    };
    ask(&request, environment)
}

fn search_needs_text() -> UsageError {
    UsageError::new(
        "files search needs TEXT, then --case, --word, --regex or --paths SPECS",
        FILES,
    )
}

fn search_query(text: &str, option_words: &[String]) -> Result<TextSearchQuery, UsageError> {
    let options =
        CommandOptions::parse(option_words, &["paths"], &["case", "word", "regex"], FILES)?;
    Ok(TextSearchQuery {
        text: text.to_owned(),
        matches_case: options.has("case"),
        matches_whole_word: options.has("word"),
        is_regular_expression: options.has("regex"),
        paths: options.get("paths").unwrap_or_default().to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage_error::Failure;

    fn refusal(words: &[&str]) -> String {
        let arguments: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
        match run_files(&arguments, &Environment::new()) {
            Err(Failure::Usage(error)) => error.message,
            _ => panic!("no usage error for {words:?}"),
        }
    }

    #[test]
    fn a_misread_files_line_is_worded_as_the_swift_helper_worded_it() {
        let needs = "files needs: list, filter [TEXT], expand PATH, collapse PATH or search TEXT";
        assert_eq!(refusal(&[]), needs);
        assert_eq!(refusal(&["list", "extra"]), needs);
        assert_eq!(refusal(&["expand"]), needs);
        assert_eq!(refusal(&["filter", "a", "b"]), needs);
        assert_eq!(
            refusal(&["search"]),
            "files search needs TEXT, then --case, --word, --regex or --paths SPECS"
        );
        assert_eq!(
            refusal(&["search", "x", "--loud"]),
            "unexpected argument --loud"
        );
    }

    #[test]
    fn search_options_set_the_query_and_text_after_a_double_dash_may_start_with_one() {
        let options: Vec<String> = ["--case", "--paths", "src/ !*.md", "--regex"]
            .map(str::to_owned)
            .to_vec();

        let query = search_query("-x", &options).unwrap();

        assert_eq!(
            query,
            TextSearchQuery {
                text: "-x".to_owned(),
                matches_case: true,
                matches_whole_word: false,
                is_regular_expression: true,
                paths: "src/ !*.md".to_owned(),
            }
        );
        let (words, _) = positionals(&["--case", "--", "-x"].map(str::to_owned));
        assert_eq!(words, ["-x"]);
    }
}
