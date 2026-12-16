use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

static ENCODING: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"^(\u{FEFF}?\s*<\?xml\b[^?]*?\bencoding\s*=\s*)(?:(")[^"]*"|(')[^']*')"#).ok()
});

/// `svg` with its `<?xml?>` declaration naming UTF-8: the tab decoded the file, and a page is
/// handed its text as UTF-8 whatever encoding the declaration named on disk.
pub(crate) fn naming_utf8(svg: &str) -> Cow<'_, str> {
    match ENCODING.as_ref() {
        Some(encoding) => encoding.replace(svg, "${1}${2}${3}UTF-8${2}${3}"),
        None => Cow::Borrowed(svg),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_declared_encoding_becomes_utf8_in_either_quotes_and_nothing_else_changes() {
        let cases = [
            (
                r#"<?xml version="1.0" encoding="ISO-8859-1"?><svg/>"#,
                r#"<?xml version="1.0" encoding="UTF-8"?><svg/>"#,
            ),
            (
                "\u{FEFF}<?xml version='1.0' encoding='Shift_JIS'?><svg/>",
                "\u{FEFF}<?xml version='1.0' encoding='UTF-8'?><svg/>",
            ),
            (
                r#"<?xml version="1.0"?><svg/>"#,
                r#"<?xml version="1.0"?><svg/>"#,
            ),
            (
                r#"<svg><text>encoding="latin1"</text></svg>"#,
                r#"<svg><text>encoding="latin1"</text></svg>"#,
            ),
        ];
        for (written, expected) in cases {
            assert_eq!(naming_utf8(written), expected);
        }
    }
}
