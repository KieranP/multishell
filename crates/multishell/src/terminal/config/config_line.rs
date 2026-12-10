use super::setting::Setting;

const BLANKS: &[char] = &[' ', '\t'];
const LINE_END_BLANKS: &[char] = &[' ', '\t', '\r'];

/// Ghostty ends a line at `\n` or `\r\n` and nowhere else; the `\r` goes with
/// the line's trailing blanks.
pub(crate) fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n')
}

/// The key as written and the value as Ghostty's line iterator hands them on.
/// Only spaces, tabs and carriage returns are trimmed: a trailing no-break
/// space stays part of the value, as it does in Ghostty.
pub(crate) fn setting(line: &str) -> Option<Setting> {
    let trimmed = line.trim_matches(LINE_END_BLANKS);
    if trimmed.starts_with('#') {
        return None;
    }
    let (key, value) = trimmed.split_once('=')?;
    let key = key.trim_matches(BLANKS);
    if key.is_empty() {
        return None;
    }
    Some(Setting {
        key: key.to_owned(),
        value: unquoted(value.trim_matches(BLANKS)).to_owned(),
    })
}

pub(crate) fn unquoted(value: &str) -> &str {
    if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(line: &str) -> Option<(String, String)> {
        setting(line).map(|setting| (setting.key, setting.value))
    }

    #[test]
    fn a_setting_is_split_at_its_first_equals_sign() {
        assert_eq!(
            pair("keybind = super+a=text:="),
            Some(("keybind".into(), "super+a=text:=".into()))
        );
    }

    #[test]
    fn a_stray_carriage_return_is_trimmed_with_the_line_end() {
        assert_eq!(
            pair("cursor-style = bar\r"),
            Some(("cursor-style".into(), "bar".into()))
        );
    }

    #[test]
    fn a_trailing_no_break_space_stays_in_the_value() {
        assert_eq!(
            pair("copy-on-select = true\u{00A0}"),
            Some(("copy-on-select".into(), "true\u{00A0}".into()))
        );
    }

    #[test]
    fn a_quoted_value_loses_its_quotes() {
        assert_eq!(
            pair("term = \"xterm-256color\""),
            Some(("term".into(), "xterm-256color".into()))
        );
    }

    #[test]
    fn comments_blank_lines_and_lines_without_a_key_set_nothing() {
        assert_eq!(pair("# cursor-style = bar"), None);
        assert_eq!(pair("   "), None);
        assert_eq!(pair(" = bar"), None);
        assert_eq!(pair("cursor-style"), None);
    }

    #[test]
    fn a_carriage_return_alone_does_not_end_a_line() {
        let all: Vec<&str> = lines("a = 1\rb = 2\r\nc = 3").collect();
        assert_eq!(all, ["a = 1\rb = 2\r", "c = 3"]);
    }
}
