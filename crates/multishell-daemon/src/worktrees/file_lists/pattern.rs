//! A list entry's `*` and `?`, matched one path component at a time against
//! what is on disk, as a shell would.

use std::fs;
use std::path::Path;

use multishell_core::shared::text::slash_separated_parts;
use unicode_normalization::UnicodeNormalization;

/// The paths a listed one stands for. One with no pattern is itself, never
/// looked up; a pattern matching nothing yields nothing. Sorted.
pub(super) fn expand(path: &str, base: &Path) -> Vec<String> {
    let components = slash_separated_parts(path);
    if !components.iter().any(|it| is_pattern(it)) {
        return vec![path.to_owned()];
    }
    let mut expanded = vec![String::new()];
    for component in components {
        let joined = |prefix: &str, name: &str| match prefix.is_empty() {
            true => name.to_owned(),
            false => format!("{prefix}/{name}"),
        };
        if !is_pattern(component) {
            expanded = expanded.iter().map(|it| joined(it, component)).collect();
            continue;
        }
        expanded = expanded
            .iter()
            .flat_map(|prefix| {
                let mut names: Vec<String> = fs::read_dir(base.join(prefix))
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter_map(|entry| entry.file_name().into_string().ok())
                    .filter(|name| matches(name, component))
                    .collect();
                names.sort();
                names
                    .into_iter()
                    .map(|name| joined(prefix, &name))
                    .collect::<Vec<_>>()
            })
            .collect();
    }
    expanded
}

/// Whether one name matches one pattern component. `*` and `?` only; a
/// bracket expression is taken literally.
fn matches(name: &str, pattern: &str) -> bool {
    // By code point of the composed form, unlike a shell, so an accent typed
    // or on disk agrees.
    let name: Vec<char> = name.nfc().collect();
    let pattern: Vec<char> = pattern.nfc().collect();
    // Only a pattern spelling the dot reaches a hidden name, or `*` would take `.git`.
    if name.first() == Some(&'.') && pattern.first() != Some(&'.') {
        return false;
    }
    let (mut name_index, mut pattern_index) = (0, 0);
    let mut last_star: Option<usize> = None;
    let mut resume_at = 0;
    while let Some(character) = name.get(name_index) {
        // The star first: a name's own `*` taken as its literal left no star to backtrack to.
        if pattern.get(pattern_index) == Some(&'*') {
            last_star = Some(pattern_index);
            pattern_index += 1;
            resume_at = name_index;
        } else if pattern
            .get(pattern_index)
            .is_some_and(|it| *it == '?' || it == character)
        {
            name_index += 1;
            pattern_index += 1;
        } else if let Some(star) = last_star {
            pattern_index = star + 1;
            resume_at += 1;
            name_index = resume_at;
        } else {
            return false;
        }
    }
    let mut unmatched = pattern.iter().skip(pattern_index);
    unmatched.all(|it| *it == '*')
}

fn is_pattern(component: &str) -> bool {
    component.contains(['*', '?'])
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    #[test]
    fn a_star_and_a_question_mark_match_as_a_shells_do_but_never_a_hidden_name() {
        assert!(matches(".env.local", ".env*"));
        assert!(matches("a.txt", "?.txt"));
        assert!(matches("config.dev.json", "*.json"));
        assert!(!matches(".git", "*"));
        assert!(!matches("ab", "a"));
        assert!(matches("[x]", "[x]"));
    }

    #[test]
    fn a_pattern_matches_a_name_whatever_form_its_accent_takes() {
        assert!(matches("caf\u{e9}.txt", "cafe\u{301}*"));
    }

    #[test]
    fn a_patterned_entry_expands_to_the_sorted_names_on_disk_and_a_plain_one_stays_itself() {
        let base = scratch_dir("pattern");
        fs::create_dir_all(base.path().join("apps/web")).unwrap();
        fs::create_dir_all(base.path().join("apps/api")).unwrap();
        fs::write(base.path().join("apps/web/.env"), "").unwrap();
        fs::write(base.path().join("apps/api/.env"), "").unwrap();

        assert_eq!(
            expand("apps/*/.env", base.path()),
            ["apps/api/.env", "apps/web/.env"]
        );
        assert_eq!(expand("missing/.env", base.path()), ["missing/.env"]);
        assert!(expand("missing/*", base.path()).is_empty());
    }
}
