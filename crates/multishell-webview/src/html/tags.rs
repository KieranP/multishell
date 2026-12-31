use std::ops::Range;

use super::escaped;
use crate::replaced_ranges::with_replacements;

pub(super) enum Markup<'html> {
    OpeningTag(Tag<'html>),
    /// Text, closing tags and comments, as written.
    Other(&'html str),
}

pub(super) struct Tag<'html> {
    text: &'html str,
    name: &'html str,
    attributes: Vec<Attribute<'html>>,
}

struct Attribute<'html> {
    name: &'html str,
    /// Where its value is in the tag's text, without the quotes.
    value: Option<Range<usize>>,
    /// From its name to its value's closing quote.
    written: Range<usize>,
}

pub(super) enum AttributeChange {
    Keep,
    /// With this value, escaped and quoted as it is written out.
    Replace(String),
    Remove,
}

impl<'html> Tag<'html> {
    /// The tag as written, but for each value that `rewrite` answers with a new one,
    /// itself as it is to be written.
    pub(super) fn with_written_values(
        &self,
        rewrite: impl Fn(&str, &'html str) -> Option<String>,
    ) -> String {
        self.with_ranges(|attribute, value| {
            let range = attribute.value.clone()?;
            Some((range, rewrite(attribute.name, value)?))
        })
    }

    /// The tag as written, but for each attribute with a value that `decide` changes.
    pub(super) fn with_attributes(
        &self,
        mut decide: impl FnMut(&str, &'html str) -> AttributeChange,
    ) -> String {
        self.with_ranges(|attribute, value| {
            let written = match decide(attribute.name, value) {
                AttributeChange::Keep => return None,
                AttributeChange::Replace(value) => {
                    format!("{}=\"{}\"", attribute.name, escaped(&value))
                }
                AttributeChange::Remove => String::new(),
            };
            Some((attribute.written.clone(), written))
        })
    }

    pub(super) fn is_named(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }

    /// The value as written of the first attribute called `name`, the one a browser reads.
    pub(super) fn value(&self, name: &str) -> Option<&'html str> {
        let named = |attribute: &&Attribute<'_>| attribute.name.eq_ignore_ascii_case(name);
        let attribute = self.attributes.iter().find(named)?;
        self.text.get(attribute.value.clone()?)
    }

    fn with_ranges(
        &self,
        mut replaced: impl FnMut(&Attribute<'html>, &'html str) -> Option<(Range<usize>, String)>,
    ) -> String {
        let replacements = self.attributes.iter().filter_map(|attribute| {
            let value = self.text.get(attribute.value.clone()?)?;
            replaced(attribute, value)
        });
        with_replacements(self.text, replacements)
    }
}

/// `html` with each opening tag as `rewrite` writes it and the rest as it stands.
pub(super) fn with_opening_tags(html: &str, mut rewrite: impl FnMut(&Tag<'_>) -> String) -> String {
    let mut written = String::with_capacity(html.len());
    for piece in split(html) {
        match piece {
            Markup::OpeningTag(tag) => written.push_str(&rewrite(&tag)),
            Markup::Other(text) => written.push_str(text),
        }
    }
    written
}

/// `html` cut at its tags as the HTML standard's tokenizer finds them, so a `>` in a quoted value
/// ends none. One left open at the end is text: a parser drops it and what follows.
pub(super) fn split(html: &str) -> Vec<Markup<'_>> {
    let mut pieces = Vec::new();
    let mut text_start = 0;
    let mut position = 0;
    while let Some(found) = html.get(position..).and_then(|rest| rest.find('<')) {
        let start = position + found;
        let closing = html.as_bytes().get(start + 1) == Some(&b'/');
        let name_start = start + 1 + usize::from(closing);
        match html.as_bytes().get(name_start) {
            Some(byte) if byte.is_ascii_alphabetic() => {
                let Some((tag, end)) = tag(html, start, name_start) else {
                    break;
                };
                position = end;
                if closing {
                    continue;
                }
                if text_start < start {
                    let text = html.get(text_start..start).unwrap_or_default();
                    pieces.push(Markup::Other(text));
                }
                pieces.push(Markup::OpeningTag(tag));
                text_start = end;
            }
            _ => match comment_end(html, start) {
                Some(end) => position = end,
                None => break,
            },
        }
    }
    if text_start < html.len() {
        let text = html.get(text_start..).unwrap_or_default();
        pieces.push(Markup::Other(text));
    }
    pieces
}

/// Where the comment opened by the `<` at `start` ends, or just past a `<` that opens none;
/// `None` for a comment running to the end.
fn comment_end(html: &str, start: usize) -> Option<usize> {
    let rest = html.get(start..)?;
    let end = if rest.starts_with("<!--") {
        // From its second character, as `<!-->` is a whole comment.
        rest.get(2..)?.find("-->")? + 2 + "-->".len()
    } else if ["<!", "</", "<?"].iter().any(|open| rest.starts_with(open)) {
        rest.find('>')? + 1
    } else {
        1
    };
    Some(start + end)
}

/// The tag whose `<` is at `start` and where it ends, `None` where nothing closes it.
fn tag(html: &str, start: usize, name_start: usize) -> Option<(Tag<'_>, usize)> {
    let next = |from: usize, is_wanted: fn(u8) -> bool| {
        html.as_bytes()
            .get(from..)?
            .iter()
            .position(|byte| is_wanted(*byte))
            .map(|offset| from + offset)
    };
    let name_end = next(name_start, |byte| ends_unquoted(byte) || byte == b'/')?;
    let name = html.get(name_start..name_end)?;
    let mut attributes = Vec::new();
    let mut position = name_end;
    loop {
        position = next(position, |byte| !byte.is_ascii_whitespace() && byte != b'/')?;
        if html.as_bytes().get(position) == Some(&b'>') {
            break;
        }
        let name_start = position;
        // An `=` where a name starts is the name's first character.
        let name_end = next(name_start + 1, |byte| {
            ends_unquoted(byte) || matches!(byte, b'/' | b'=')
        })?;
        position = name_end;
        let mut value = None;
        let equals = next(name_end, |byte| !byte.is_ascii_whitespace())?;
        if html.as_bytes().get(equals) == Some(&b'=') {
            let value_start = next(equals + 1, |byte| !byte.is_ascii_whitespace())?;
            let (inner, end) = match html.as_bytes().get(value_start)? {
                b'"' => {
                    let close = next(value_start + 1, |byte| byte == b'"')?;
                    (value_start + 1..close, close + 1)
                }
                b'\'' => {
                    let close = next(value_start + 1, |byte| byte == b'\'')?;
                    (value_start + 1..close, close + 1)
                }
                _ => {
                    let end = next(value_start, ends_unquoted)?;
                    (value_start..end, end)
                }
            };
            value = Some(inner.start - start..inner.end - start);
            position = end;
        }
        attributes.push(Attribute {
            name: html.get(name_start..name_end)?,
            value,
            written: name_start - start..position - start,
        });
    }
    let end = position + 1;
    let tag = Tag {
        text: html.get(start..end)?,
        name,
        attributes,
    };
    Some((tag, end))
}

fn ends_unquoted(byte: u8) -> bool {
    byte.is_ascii_whitespace() || byte == b'>'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(html: &str) -> Vec<String> {
        split(html)
            .iter()
            .map(|piece| match piece {
                Markup::OpeningTag(tag) => format!("opening {}", tag.text),
                Markup::Other(text) => format!("other {text}"),
            })
            .collect()
    }

    fn upcased(tag: &str) -> String {
        with_opening_tags(tag, |tag| {
            tag.with_written_values(|name, value| {
                ["href", "src"]
                    .contains(&name)
                    .then(|| value.to_uppercase())
            })
        })
    }

    #[test]
    fn html_is_cut_at_its_opening_tags_and_kept_whole() {
        let html = "a <b class='x'>c</b > 1 < 2 <br/>";

        assert_eq!(
            written(html),
            [
                "other a ",
                "opening <b class='x'>",
                "other c</b > 1 < 2 ",
                "opening <br/>",
            ]
        );
    }

    #[test]
    fn a_bracket_in_a_quoted_value_ends_no_tag() {
        assert_eq!(
            written("<a title=\"x>y\">z"),
            ["opening <a title=\"x>y\">", "other z"]
        );
    }

    #[test]
    fn a_tag_inside_a_comment_is_text() {
        for comment in ["<!-- <img> -->", "<!--><!x <i>", "<?php <i>"] {
            let html = format!("{comment}<b>");
            let pieces = written(&html);
            assert_eq!(pieces.len(), 2, "{pieces:?}");
            assert_eq!(pieces[1], "opening <b>");
        }
    }

    #[test]
    fn a_comment_or_tag_never_closed_is_text_to_the_end() {
        for html in [
            "<!-- <img src=a>",
            "<a href=\"<b>",
            "<a <a <a",
            "<a href=",
            "<",
        ] {
            assert_eq!(written(html), [format!("other {html}")]);
        }
    }

    #[test]
    fn a_prepend_character_before_the_closing_quote_is_kept() {
        assert_eq!(upcased("<img src=\"a\u{600}\">"), "<img src=\"A\u{600}\">");
    }

    #[test]
    fn a_value_is_found_however_its_attribute_is_spaced_and_quoted() {
        for (html, expected) in [
            ("<img/src=\"a\">", "<img/src=\"A\">"),
            ("<img alt=\"x\"src='a'>", "<img alt=\"x\"src='A'>"),
            (
                "<img alt='x src=\"' src=\"a\">",
                "<img alt='x src=\"' src=\"A\">",
            ),
            ("<img alt=it's src=a>", "<img alt=it's src=A>"),
            ("<img\nsrc\n=\na\n>", "<img\nsrc\n=\nA\n>"),
            ("<img hidden src=a/>", "<img hidden src=A/>"),
            (
                "<img alt=\"é\" =src=a src=b>",
                "<img alt=\"é\" =src=a src=B>",
            ),
        ] {
            assert_eq!(upcased(html), expected);
        }
    }
}
