//! A Svelte file as its grammar is given it, each `>` and bare `&` in text content a space. The
//! grammar's text refuses both, and past a few lines its recovery leaves the rest one error.

use std::borrow::Cow;

use crate::bytes::{blanked, index_past, is_html_whitespace, is_line_break};

const QUOTES: &[u8] = b"\"'";
const COMMENT_OPENING: &[u8] = b"<!--";
const COMMENT_CLOSING: &[u8] = b"-->";
const RAW_TEXT_TAGS: [&[u8]; 2] = [b"script", b"style"];
/// Templates nested deeper are not read as templates at all: the grammar's scanner recurses
/// per level, as this does, and 2,000 overflowed a worker thread's stack.
const DEEPEST_TEMPLATE_NESTING: usize = 256;

struct TemplatesNestTooDeep;

/// The same length, so every node's range is the source's.
pub(super) fn input(source: &str) -> Cow<'_, str> {
    match text_content_to_blank(source.as_bytes()) {
        Ok(blanks) if blanks.is_empty() => Cow::Borrowed(source),
        Ok(blanks) => Cow::Owned(spaced(source, blanks)),
        Err(TemplatesNestTooDeep) => {
            let backticks_blanked = source.replace('`', " ");
            let blanks = text_content_to_blank(backticks_blanked.as_bytes()).unwrap_or_default();
            Cow::Owned(spaced(&backticks_blanked, blanks))
        }
    }
}

fn spaced(text: &str, blanks: Vec<usize>) -> String {
    blanked(
        text,
        blanks.into_iter().map(|index| index..index + 1),
        |_| false,
    )
}

/// Where each `>` and bare `&` in text content sits.
fn text_content_to_blank(bytes: &[u8]) -> Result<Vec<usize>, TemplatesNestTooDeep> {
    let mut blanks = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'<' => index = markup_end(index, bytes)?,
            b'{' => index = expression_end(index, bytes)?,
            b'>' => {
                blanks.push(index);
                index += 1;
            }
            b'&' if !starts_character_reference(index, bytes) => {
                blanks.push(index);
                index += 1;
            }
            _ => index += 1,
        }
    }
    Ok(blanks)
}

/// Past a comment, a doctype or an end tag, or a start tag and, for `script` or `style` in
/// lowercase, its body; a `<` before no tag name is text, as the grammar reads it.
fn markup_end(start: usize, bytes: &[u8]) -> Result<usize, TemplatesNestTooDeep> {
    if bytes[start..].starts_with(COMMENT_OPENING) {
        return Ok(index_past(
            bytes,
            COMMENT_CLOSING,
            start + COMMENT_OPENING.len(),
        ));
    }
    let next = start + 1;
    let Some(&first) = bytes.get(next) else {
        return Ok(next);
    };
    if first == b'/' || first == b'!' {
        return Ok(index_past(bytes, b">", next));
    }
    if !first.is_ascii_alphabetic() {
        return Ok(next);
    }
    let tag_end = start_tag_end(next, bytes)?;
    let name_end = bytes[next..tag_end]
        .iter()
        .position(|&byte| is_html_whitespace(byte) || byte == b'/' || byte == b'>')
        .map_or(tag_end, |offset| next + offset);
    let name = &bytes[next..name_end];
    let closes_open = bytes[tag_end - 1] == b'>' && bytes[tag_end - 2] != b'/';
    match RAW_TEXT_TAGS.iter().find(|tag| **tag == name) {
        Some(tag) if closes_open => Ok(raw_text_end(tag, tag_end, bytes)),
        _ => Ok(tag_end),
    }
}

fn start_tag_end(start: usize, bytes: &[u8]) -> Result<usize, TemplatesNestTooDeep> {
    let mut index = start;
    while index < bytes.len() {
        match bytes[index] {
            b'>' => return Ok(index + 1),
            b'{' => index = expression_end(index, bytes)?,
            byte if QUOTES.contains(&byte) => index = quoted_value_end(index, bytes)?,
            _ => index += 1,
        }
    }
    Ok(index)
}

fn quoted_value_end(start: usize, bytes: &[u8]) -> Result<usize, TemplatesNestTooDeep> {
    let mut index = start + 1;
    while index < bytes.len() {
        if bytes[index] == bytes[start] {
            return Ok(index + 1);
        }
        index = if bytes[index] == b'{' {
            expression_end(index, bytes)?
        } else {
            index + 1
        };
    }
    Ok(index)
}

/// At the `<` of the closing tag, matched in any case as the grammar's scanner matches it.
fn raw_text_end(name: &[u8], start: usize, bytes: &[u8]) -> usize {
    let mut index = start;
    while let Some(offset) = bytes[index..].iter().position(|&byte| byte == b'<') {
        let opening = index + offset;
        let name_start = opening + 2;
        if name_start + name.len() <= bytes.len()
            && bytes[opening + 1] == b'/'
            && bytes[name_start..name_start + name.len()].eq_ignore_ascii_case(name)
        {
            return opening;
        }
        index = opening + 1;
    }
    bytes.len()
}

/// Past the `}` closing the `{` at `start`, skipping JavaScript's strings and comments as the
/// grammar's scanner does; its `\` escapes nothing, so `{/\}/}` ends at the first `}`.
fn expression_end(start: usize, bytes: &[u8]) -> Result<usize, TemplatesNestTooDeep> {
    let mut depth = 0;
    let mut index = start + 1;
    while index < bytes.len() {
        let next = bytes.get(index + 1).copied();
        match bytes[index] {
            b'}' if depth == 0 => return Ok(index + 1),
            b'}' => {
                depth -= 1;
                index += 1;
            }
            b'{' => {
                depth += 1;
                index += 1;
            }
            b'`' => index = template_end(index, bytes, 1)?,
            b'/' if next == Some(b'*') => index = index_past(bytes, b"*/", index + 2),
            b'/' if next == Some(b'/') => {
                index = bytes[index..]
                    .iter()
                    .position(|&byte| is_line_break(byte))
                    .map_or(bytes.len(), |offset| index + offset)
                    + 1;
            }
            byte if QUOTES.contains(&byte) => index = string_end(index, bytes),
            _ => index += 1,
        }
    }
    Ok(bytes.len())
}

fn string_end(start: usize, bytes: &[u8]) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        if bytes[index] == bytes[start] {
            return index + 1;
        }
        index += if bytes[index] == b'\\' { 2 } else { 1 };
    }
    bytes.len()
}

fn template_end(start: usize, bytes: &[u8], nesting: usize) -> Result<usize, TemplatesNestTooDeep> {
    if nesting > DEEPEST_TEMPLATE_NESTING {
        return Err(TemplatesNestTooDeep);
    }
    let mut index = start + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'`' => return Ok(index + 1),
            b'\\' => index += 2,
            b'$' if bytes.get(index + 1) == Some(&b'{') => {
                index = substitution_end(index + 1, bytes, nesting)?;
            }
            _ => index += 1,
        }
    }
    Ok(bytes.len())
}

/// Past the `}` closing a template's `${`, read as the grammar's scanner reads it: a `\`
/// escapes the byte after it, and a comment hides no brace.
fn substitution_end(
    start: usize,
    bytes: &[u8],
    nesting: usize,
) -> Result<usize, TemplatesNestTooDeep> {
    let mut depth = 0;
    let mut index = start + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'}' if depth == 0 => return Ok(index + 1),
            b'}' => {
                depth -= 1;
                index += 1;
            }
            b'{' => {
                depth += 1;
                index += 1;
            }
            b'\\' => index += 2,
            b'`' => index = template_end(index, bytes, nesting + 1)?,
            byte if QUOTES.contains(&byte) => index = string_end(index, bytes),
            _ => index += 1,
        }
    }
    Ok(bytes.len())
}

/// `&` and a letter, `&#` and a digit or `&#x` and a hex digit, as the grammar's entity begins.
fn starts_character_reference(index: usize, bytes: &[u8]) -> bool {
    let at = |offset: usize| bytes.get(index + offset).copied();
    match (at(1), at(2), at(3)) {
        (Some(letter), _, _) if letter.is_ascii_alphabetic() => true,
        (Some(b'#'), Some(digit), _) if digit.is_ascii_digit() => true,
        (Some(b'#'), Some(b'x' | b'X'), Some(hex)) => hex.is_ascii_hexdigit(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::input;

    #[test]
    fn a_greater_than_and_a_bare_ampersand_in_text_become_spaces() {
        assert_eq!(input("<p>a > b & c &1 &#</p>"), "<p>a   b   c  1  #</p>");
    }

    #[test]
    fn markup_scripts_styles_comments_and_expressions_keep_theirs() {
        for text in [
            "<p>&amp; &lt &#62; &#x3E; &#X3e;</p>",
            "<a title=\"x > y\" alt='&' onclick={() => go(\"}\")}>z</a>",
            "<p class=\"a {b > c ? '\"' : d}\">e</p>",
            "<input {...rest} bind:value={a > b} />",
            "<!-- a > b & c -->",
            "<!DOCTYPE html>",
            "<a\n  href=\"x\">y</a\n>",
            "<script>a > b && c</script>",
            "<script lang=\"ts\">let a: Array<B> = c && d</sCrIpT>",
            "<style>a > b {}</style>",
            "{a > b && c}",
            "{#if a > b}x{:else if c > d}y{/if}",
            "{#each xs as x (x.id > 1)}<li/>{/each}",
            "{`${\"}\"}` > 1}",
            "{a /* } */ > b}",
            "{a // }\n > b}",
        ] {
            assert_eq!(input(text), text);
        }
    }

    #[test]
    fn text_after_an_expression_or_tag_holding_a_closing_brace_in_a_string_is_still_blanked() {
        let text = "{\"}\" > 1} > <p a={'}'}>&</p> > <script>x > y</script> >";

        assert_eq!(
            input(text),
            "{\"}\" > 1}   <p a={'}'}> </p>   <script>x > y</script>  "
        );
    }

    #[test]
    fn a_backslash_outside_a_string_escapes_nothing_so_the_brace_after_it_ends_the_expression() {
        assert_eq!(input("{/\\}<p>></p>"), "{/\\}<p> </p>");
    }

    #[test]
    fn a_backslash_in_a_template_substitution_escapes_the_brace_after_it() {
        assert_eq!(input("{`${a \\}`}<p>></p>"), "{`${a \\}`}<p>></p>");
    }

    #[test]
    fn two_thousand_nested_templates_are_read_without_overflowing_the_stack() {
        let nested = format!("{}{}", "`${".repeat(2_000), "}`".repeat(2_000));
        let text = format!("{{{nested}}}<p>></p>");

        assert!(input(&text).ends_with("<p> </p>"));
    }

    #[test]
    fn an_uppercase_script_is_a_component_whose_body_is_markup() {
        assert_eq!(input("<SCRIPT>a > b</SCRIPT>"), "<SCRIPT>a   b</SCRIPT>");
    }

    #[test]
    fn a_self_closing_script_has_no_body_to_skip() {
        assert_eq!(input("<script /><p>></p>"), "<script /><p> </p>");
    }

    #[test]
    fn an_unclosed_tag_expression_or_comment_runs_to_the_end() {
        for text in [
            "<p a=\"> b",
            "{a > b",
            "<!-- > b",
            "<style>a > b",
            "{`${a > b",
        ] {
            assert_eq!(input(text), text);
        }
    }
}
