//! `files`: the Files panel's list, its filter and folders, and a search.

use multishell_daemon::control::ControlRequest;
use multishell_git::TextSearchQuery;

use super::FILES;
use crate::Environment;
use crate::arguments::{no_options, positionals};
use crate::command_options::CommandOptions;
use crate::control::{ask, ask_without_timeout};
use crate::outcome::{Outcome, UsageError};
use crate::usage::{misread_words, subcommand_of};

pub(super) fn run_files(arguments: &[String], environment: &Environment) -> Outcome {
    let (subcommand, rest) = subcommand_of(FILES, arguments)?;
    let (words, option_words) = positionals(rest);
    if subcommand == "search" {
        let [text] = words.as_slice() else {
            return Err(search_needs_text().into());
        };
        if text.is_empty() {
            return Err(search_needs_text().into());
        }
        let query = search_query(text, &option_words)?;
        return ask_without_timeout(&ControlRequest::SearchFiles { query }, environment);
    }
    no_options(&option_words)?;
    let request = match (subcommand, words.as_slice()) {
        ("list", []) => ControlRequest::ListFiles {},
        ("filter", [] | [_]) => ControlRequest::FilterFiles {
            text: words.first().cloned().unwrap_or_default(),
        },
        (verb @ ("expand" | "collapse"), [path]) => ControlRequest::SetFilesFolderExpanded {
            path: path.clone(),
            expanded: verb == "expand",
        },
        _ => {
            return Err(misread_words(FILES, subcommand).into());
        }
    };
    ask(&request, environment)
}

fn search_needs_text() -> UsageError {
    UsageError::new("files search needs TEXT, then --case, --word, --regex or --paths SPECS")
}

fn search_query(text: &str, option_words: &[String]) -> Result<TextSearchQuery, UsageError> {
    let options = CommandOptions::parse(option_words, &["paths"], &["case", "word", "regex"])?;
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
    use crate::test_support::{usage_message, words};

    fn refusal(line: &[&str]) -> String {
        usage_message(run_files(&words(line), &Environment::new()))
    }

    #[test]
    fn wrong_words_are_answered_with_the_ones_their_subcommand_takes() {
        assert_eq!(refusal(&["list", "extra"]), "files list takes no words");
        assert_eq!(refusal(&["expand"]), "files expand takes PATH");
        assert_eq!(refusal(&["filter", "a", "b"]), "files filter takes [TEXT]");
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
        let options = words(&["--case", "--paths", "src/ !*.md", "--regex"]);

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
        let (text, _) = positionals(&words(&["--case", "--", "-x"]));
        assert_eq!(text, ["-x"]);
    }
}
