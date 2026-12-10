use std::collections::HashMap;

/// Printed on a line of its own before `env -0`, after any greeting the rc
/// files wrote: a greeting shaped like `KEY=` was taken for a variable.
pub(super) const START_MARKER: &str = "__multishell_env__";

/// What `env -0` printed after the marker. Without one, an entry begins at the
/// first line reading `KEY=`, which a greeting can fool.
pub(super) fn parse_environment_dump(text: &str) -> HashMap<String, String> {
    let marked = text
        .find(&format!("\n{START_MARKER}\n"))
        .map(|start| &text[start + START_MARKER.len() + 2..]);
    marked
        .unwrap_or(text)
        .split('\0')
        .filter(|entry| !entry.is_empty())
        .filter_map(|entry| match marked {
            Some(_) => Some(entry),
            None => entry_after_greeting(entry),
        })
        .filter_map(|entry| entry.split_once('='))
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
}

/// The first line of `entry` that reads as `KEY=`. A greeting with no final
/// newline is not told from the key it runs into.
fn entry_after_greeting(entry: &str) -> Option<&str> {
    let mut rest = entry;
    loop {
        if let Some((key, _)) = rest.split_once('=')
            && !key.is_empty()
            && !key.contains([' ', '\n'])
        {
            return Some(rest);
        }
        rest = &rest[rest.find('\n')? + 1..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn nul_separated_output_parses_including_values_with_newlines_and_equals() {
        let text = "PATH=/opt/homebrew/bin:/usr/bin\0MULTI=line one\nline two\0EQ=a=b=c\0BROKEN\0";
        assert_eq!(
            parse_environment_dump(text),
            map(&[
                ("PATH", "/opt/homebrew/bin:/usr/bin"),
                ("MULTI", "line one\nline two"),
                ("EQ", "a=b=c"),
            ])
        );
    }

    #[test]
    fn an_rc_file_greeting_before_the_first_entry_does_not_become_a_key() {
        let text = "Welcome back!\nHave a nice day\nHOME=/Users/dev\0PATH=/bin\0";
        assert_eq!(
            parse_environment_dump(text),
            map(&[("HOME", "/Users/dev"), ("PATH", "/bin")])
        );
    }

    #[test]
    fn the_marker_is_found_after_a_greeting_ending_in_a_carriage_return() {
        let text =
            "plugins=loaded\r\n__multishell_env__\nPATH=/opt/bin:/usr/bin\0HOME=/Users/dev\0";
        assert_eq!(
            parse_environment_dump(text),
            map(&[("PATH", "/opt/bin:/usr/bin"), ("HOME", "/Users/dev")])
        );
    }

    #[test]
    fn a_value_starting_with_a_combining_mark_is_kept() {
        let parsed = parse_environment_dump("FOO=\u{0301}bar\0HOME=/Users/dev\0");
        assert_eq!(parsed["FOO"], "\u{0301}bar");
    }

    #[test]
    fn a_greeting_holding_an_equals_sign_still_leaves_the_first_entry_its_key() {
        let text = "==== welcome ====\nPATH=/bin\0HOME=/Users/dev\0";
        assert_eq!(
            parse_environment_dump(text),
            map(&[("PATH", "/bin"), ("HOME", "/Users/dev")])
        );
    }

    #[test]
    fn only_what_follows_the_marker_is_the_environment() {
        let text = format!("motd=hi\n{START_MARKER}\nHOME=/u\0PATH=/bin\0");
        assert_eq!(
            parse_environment_dump(&text),
            map(&[("HOME", "/u"), ("PATH", "/bin")])
        );
    }
}
