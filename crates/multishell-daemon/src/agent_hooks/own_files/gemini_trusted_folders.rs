//! Gemini's `trustedFolders.json`, its rules in file order: Gemini 0.66's
//! `isPathTrusted` takes the longest normalised path in UTF-16 units, the first on a tie.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use multishell_core::on_disk::{comparable_path, components_under};
use multishell_core::shared::path_id::path_as_id;
use multishell_core::shared::text::utf16_length;

use crate::agent_hooks::json::comments::without_comments;
use crate::agent_hooks::json::object_keys::object_keys;
use crate::agent_hooks::json::object_of;

const TRUST_FOLDER: &str = "TRUST_FOLDER";
const TRUST_PARENT: &str = "TRUST_PARENT";
const DO_NOT_TRUST: &str = "DO_NOT_TRUST";

struct Rule {
    path: String,
    level: String,
}

pub(super) struct GeminiTrustedFolders {
    rules: Vec<Rule>,
}

impl GeminiTrustedFolders {
    /// Comments allowed, as Gemini reads it; `None` for no object of strings. A path named
    /// twice keeps its first place and its last level, as `JSON.parse` leaves it.
    pub(super) fn parse(text: &str) -> Option<GeminiTrustedFolders> {
        let stripped = without_comments(text);
        let object = object_of(serde_json::from_str(&stripped).ok()?)?;
        let mut levels = Vec::new();
        for (path, level) in object {
            levels.push((path, level.as_str()?.to_owned()));
        }
        let positions = first_places(&stripped);
        levels.retain(|(_, level)| {
            [TRUST_FOLDER, TRUST_PARENT, DO_NOT_TRUST].contains(&level.as_str())
        });
        levels.sort_by_key(|(path, _)| positions.get(path).copied().unwrap_or(usize::MAX));
        // Gemini keys each rule by its normalised path: spellings of one folder become
        // one rule, in the first one's place, with the last one's level.
        let mut rules: Vec<Rule> = Vec::new();
        let mut place_of_path: HashMap<String, usize> = HashMap::new();
        for (path, level) in levels {
            let path = normalised(&path);
            let place = place_of_path.get(&path);
            match place.and_then(|place| rules.get_mut(*place)) {
                Some(rule) => rule.level = level,
                None => {
                    place_of_path.insert(path.clone(), rules.len());
                    rules.push(Rule { path, level });
                }
            }
        }
        Some(GeminiTrustedFolders { rules })
    }

    /// The longest rule covering `folder` decides, a parent rule standing for the
    /// folder above it; no rule is no trust.
    pub(super) fn trusts(&self, folder: &str) -> bool {
        let target = comparable_path(Path::new(folder));
        let mut decisive: Option<&Rule> = None;
        for rule in &self.rules {
            let path = Path::new(&rule.path);
            let covered = match rule.level.as_str() {
                TRUST_PARENT => path.parent().unwrap_or(path),
                _ => path,
            };
            let length = utf16_length(&rule.path);
            let is_longer = decisive.is_none_or(|it| length > utf16_length(&it.path));
            if is_longer && components_under(&target, &comparable_path(covered)).is_some() {
                decisive = Some(rule);
            }
        }
        decisive.is_some_and(|rule| rule.level == TRUST_FOLDER || rule.level == TRUST_PARENT)
    }
}

/// Gemini 0.66's `normalizePath`: absolute, then lowercased where the
/// platform's names ignore case.
fn normalised(path: &str) -> String {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| PathBuf::from(path));
    let text = path_as_id(&absolute).to_string_lossy().into_owned();
    if cfg!(target_os = "macos") {
        text.to_lowercase()
    } else {
        text
    }
}

/// Each top-level key's first place in the file, however escaped, so equal lengths
/// keep the order a map loses.
fn first_places(text: &str) -> HashMap<String, usize> {
    let mut places = HashMap::new();
    for (place, key) in object_keys(text.as_bytes()).into_iter().enumerate() {
        if key.object == 0 {
            places.entry(key.name).or_insert(place);
        }
    }
    places
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_is_not_an_object_of_strings_has_no_rules() {
        assert!(GeminiTrustedFolders::parse(r#"{"/a":1}"#).is_none());
        assert!(GeminiTrustedFolders::parse("[]").is_none());
        assert!(GeminiTrustedFolders::parse("nope").is_none());
    }

    #[test]
    fn an_unknown_level_is_no_rule() {
        let rules = GeminiTrustedFolders::parse(r#"{"/": "TRUST_EVERYTHING"}"#).unwrap();
        assert!(!rules.trusts("/tmp"));
    }

    #[test]
    fn of_two_rules_the_same_length_the_first_decides_though_its_key_is_escaped() {
        let rules = GeminiTrustedFolders::parse(
            r#"{"/multishell-r/x\u0079": "TRUST_PARENT", "/multishell-r/ab": "DO_NOT_TRUST"}"#,
        )
        .unwrap();
        assert!(rules.trusts("/multishell-r/ab/c"));
        let reversed = GeminiTrustedFolders::parse(
            r#"{"/multishell-r/ab": "DO_NOT_TRUST", "/multishell-r/xy": "TRUST_PARENT"}"#,
        )
        .unwrap();
        assert!(!reversed.trusts("/multishell-r/ab/c"));
    }
}
