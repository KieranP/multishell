//! What the crate's tests share: a typed line as its words, and what a misread one says.

use crate::outcome::{Failure, Outcome};

pub(crate) fn words(line: &[&str]) -> Vec<String> {
    line.iter().map(|word| (*word).to_owned()).collect()
}

/// For a line whose words hold no spaces; an empty one has no words.
pub(crate) fn words_of(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_owned).collect()
}

pub(crate) fn usage_message(outcome: Outcome) -> String {
    match outcome {
        Err(Failure::Usage(error)) => error.message,
        other => panic!("no usage error but {other:?}"),
    }
}
