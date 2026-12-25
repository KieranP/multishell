//! What the Search page looks for: the field's text, its toggles and paths.

use multishell_core::shared::decoding::tolerant;
use serde::{Deserialize, Serialize};

/// Sent on the helper's socket too, where a field missing or of a wrong type
/// takes its default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TextSearchQuery {
    #[serde(deserialize_with = "tolerant")]
    pub text: String,
    #[serde(deserialize_with = "tolerant")]
    pub matches_case: bool,
    #[serde(deserialize_with = "tolerant")]
    pub matches_whole_word: bool,
    #[serde(deserialize_with = "tolerant")]
    pub is_regular_expression: bool,
    /// Git pathspecs split at spaces, one starting `!` leaving its paths out.
    #[serde(deserialize_with = "tolerant")]
    pub paths: String,
}

impl TextSearchQuery {
    /// Nothing to look for: no search runs.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// The paths field's words, `!` turned into git's exclude magic.
    pub(crate) fn pathspecs(&self) -> Vec<String> {
        self.paths
            .split_whitespace()
            .filter_map(|word| match word.strip_prefix('!') {
                None => Some(word.to_owned()),
                Some("") => None,
                Some(excluded) => Some(format!(":(exclude){excluded}")),
            })
            .collect()
    }

    /// What both greps share, up to the `--` before the paths.
    pub(super) fn grep_options(&self) -> Vec<String> {
        let mut options: Vec<String> = ["-I", "-n", "--null", "--color=always"]
            .map(str::to_owned)
            .to_vec();
        options.push(
            if self.is_regular_expression {
                "-E"
            } else {
                "-F"
            }
            .to_owned(),
        );
        if !self.matches_case {
            options.push("-i".to_owned());
        }
        if self.matches_whole_word {
            options.push("-w".to_owned());
        }
        options.extend(["-e".to_owned(), self.text.clone(), "--".to_owned()]);
        options
    }
}
