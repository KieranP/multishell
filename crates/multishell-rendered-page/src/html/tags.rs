use std::ops::Range;

pub(super) enum Markup<'html> {
    ClosingTag {
        text: &'html str,
        name: &'html str,
    },
    OpeningTag(Tag<'html>),
    /// Anything else as written, comments included.
    Text(&'html str),
}

pub(super) struct Tag<'html> {
    pub(super) text: &'html str,
    name: &'html str,
    pub(super) attributes: Vec<Attribute<'html>>,
}

/// Its ranges are in its tag's text.
pub(super) struct Attribute<'html> {
    pub(super) name: &'html str,
    /// The value without its quotes.
    value: Option<Range<usize>>,
    /// From the name to the value's end.
    pub(super) written: Range<usize>,
}

impl<'html> Tag<'html> {
    pub(super) fn is_named(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }

    /// The first attribute so named, as a browser takes a repeated one.
    pub(super) fn value(&self, name: &str) -> Option<&'html str> {
        self.attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case(name))
            .and_then(|attribute| Some(&self.text[attribute.value.clone()?]))
    }

    /// The tag as written, but for each value that `rewrite` answers with a new one.
    pub(super) fn with_values(
        &self,
        rewrite: impl Fn(&str, &'html str) -> Option<String>,
    ) -> String {
        let mut html = String::with_capacity(self.text.len());
        let mut copied = 0;
        for attribute in &self.attributes {
            let Some(value) = attribute.value.clone() else {
                continue;
            };
            if let Some(rewritten) = rewrite(attribute.name, &self.text[value.clone()]) {
                html.push_str(&self.text[copied..value.start]);
                html.push_str(&rewritten);
                copied = value.end;
            }
        }
        html + &self.text[copied..]
    }
}

/// `html` cut at its tags as the HTML standard's tokenizer finds them, so a `>` in a quoted value
/// ends none. One left open at the end is text: a parser drops it and what follows.
pub(super) fn split(html: &str) -> Vec<Markup<'_>> {
    let mut pieces = Vec::new();
    let mut text_start = 0;
    let mut position = 0;
    while let Some(found) = html[position..].find('<') {
        let start = position + found;
        let after = &html.as_bytes()[start + 1..];
        let closing = after.first() == Some(&b'/');
        let name_start = start + 1 + usize::from(closing);
        match html.as_bytes().get(name_start) {
            Some(byte) if byte.is_ascii_alphabetic() => {
                let Some((tag, end)) = tag(html, start, name_start) else {
                    break;
                };
                if text_start < start {
                    pieces.push(Markup::Text(&html[text_start..start]));
                }
                pieces.push(if closing {
                    Markup::ClosingTag {
                        text: tag.text,
                        name: tag.name,
                    }
                } else {
                    Markup::OpeningTag(tag)
                });
                text_start = end;
                position = end;
            }
            _ => match comment_end(html, start) {
                Some(end) => position = end,
                None => break,
            },
        }
    }
    if text_start < html.len() {
        pieces.push(Markup::Text(&html[text_start..]));
    }
    pieces
}

/// Where the comment opened by the `<` at `start` ends, or just past a `<` that opens none;
/// `None` for a comment running to the end.
fn comment_end(html: &str, start: usize) -> Option<usize> {
    let rest = &html[start..];
    let end = if rest.starts_with("<!--") {
        // From its second character, as `<!-->` is a whole comment.
        rest[2..].find("-->")? + 2 + "-->".len()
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
        html.as_bytes()[from..]
            .iter()
            .position(|byte| is_wanted(*byte))
            .map(|offset| from + offset)
    };
    let name_end = next(name_start, |byte| ends_unquoted(byte) || byte == b'/')?;
    let mut attributes = Vec::new();
    let mut position = name_end;
    loop {
        position = next(position, |byte| !byte.is_ascii_whitespace() && byte != b'/')?;
        if html.as_bytes()[position] == b'>' {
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
        if html.as_bytes()[equals] == b'=' {
            let value_start = next(equals + 1, |byte| !byte.is_ascii_whitespace())?;
            let (inner, end) = match html.as_bytes()[value_start] {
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
            name: &html[name_start..name_end],
            value,
            written: name_start - start..position - start,
        });
    }
    let end = position + 1;
    let tag = Tag {
        text: &html[start..end],
        name: &html[name_start..name_end],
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
                Markup::ClosingTag { text, name } => format!("closing {name} {text}"),
                Markup::OpeningTag(tag) => format!("opening {} {}", tag.name, tag.text),
                Markup::Text(text) => format!("text {text}"),
            })
            .collect()
    }

    fn upcased(tag: &str) -> String {
        split(tag)
            .iter()
            .map(|piece| match piece {
                Markup::OpeningTag(tag) => tag.with_values(|name, value| {
                    ["href", "src"]
                        .contains(&name)
                        .then(|| value.to_uppercase())
                }),
                Markup::ClosingTag { text, .. } | Markup::Text(text) => (*text).to_owned(),
            })
            .collect()
    }

    #[test]
    fn html_is_cut_at_its_tags_and_put_back_whole() {
        let html = "a <b class='x'>c</b > 1 < 2 <br/>";

        assert_eq!(
            written(html),
            [
                "text a ",
                "opening b <b class='x'>",
                "text c",
                "closing b </b >",
                "text  1 < 2 ",
                "opening br <br/>",
            ]
        );
    }

    #[test]
    fn a_bracket_in_a_quoted_value_ends_no_tag() {
        assert_eq!(
            written("<a title=\"x>y\">z"),
            ["opening a <a title=\"x>y\">", "text z"]
        );
    }

    #[test]
    fn a_tag_inside_a_comment_is_text() {
        for comment in ["<!-- <img> -->", "<!--><!x <i>", "<?php <i>"] {
            let html = format!("{comment}<b>");
            let pieces = written(&html);
            assert_eq!(pieces.len(), 2, "{pieces:?}");
            assert_eq!(pieces[1], "opening b <b>");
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
            assert_eq!(written(html), [format!("text {html}")]);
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
