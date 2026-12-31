//! What a recorded run of a service's tool is named: its program and first words.

use std::ffi::OsStr;
use std::path::Path;

/// `gh pr list`: the words before the first flag that say what was asked.
const MOST_WORDS: usize = 2;

pub(super) fn tool_command_name(tool: &Path, arguments: &[impl AsRef<OsStr>]) -> Option<String> {
    let mut name = tool.file_name()?.to_string_lossy().into_owned();
    let words = arguments
        .iter()
        .map(|argument| argument.as_ref().to_string_lossy())
        .take_while(|word| !word.starts_with('-'));
    for word in words.take(MOST_WORDS) {
        name.push(' ');
        name.push_str(&word);
    }
    Some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_service_tool_is_named_by_up_to_two_words_before_its_first_flag() {
        for (line, name) in [
            ("/opt/bin/gh pr list --head mine", "gh pr list"),
            ("gh api repos/a/b/pulls", "gh api repos/a/b/pulls"),
            ("gh --version", "gh"),
            ("circleci run list now", "circleci run list"),
        ] {
            let mut words = line.split(' ');
            let tool = Path::new(words.next().unwrap());
            let arguments: Vec<&str> = words.collect();
            let named = tool_command_name(tool, &arguments);
            assert_eq!(named.as_deref(), Some(name), "{line}");
        }
    }
}
