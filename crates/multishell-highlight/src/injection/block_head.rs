//! The parts of a Svelte block head its grammar leaves in one `svelte_raw_text`, by a scanner
//! of our own rather than a TypeScript parse: docs/design/files/syntax-highlighting.md says why.

mod scanned;

use std::ops::Range;

use scanned::{Scanned, is_word};

use crate::bytes::index_where;

const AWAIT_KEYWORDS: [&str; 2] = ["then", "catch"];

pub(super) struct EachParameter {
    pub(super) pattern: Range<usize>,
    pub(super) key: Option<Range<usize>>,
}

pub(super) struct AwaitHead {
    pub(super) promise: Range<usize>,
    pub(super) keyword: Option<Range<usize>>,
    pub(super) pattern: Option<Range<usize>>,
}

/// `item, i (item.id)`: the pattern, and the key where parentheses close the head. No pattern
/// ends in a call, so closing parentheses after one are always the key. In bytes of `head`.
pub(super) fn each_parameter_parts(head: &str) -> EachParameter {
    let scanned = Scanned::new(head);
    let whole = EachParameter {
        pattern: 0..head.len(),
        key: None,
    };
    let Some(end) = scanned.last_non_whitespace_before(scanned.len()) else {
        return whole;
    };
    let Some(open) = scanned.opening_parenthesis_of(end) else {
        return whole;
    };
    if scanned.depth(open) != Some(0) || scanned.last_non_whitespace_before(open).is_none() {
        return whole;
    }
    EachParameter {
        pattern: 0..scanned.byte(open),
        key: Some(scanned.byte(open)..scanned.byte(end + 1)),
    }
}

/// `load() then value`: the promise, its `then` or `catch`, and the pattern after it, in bytes of
/// `head`. Where `then`, a legal name, is the keyword: docs/design/files/syntax-highlighting.md.
pub(super) fn await_head_parts(head: &str) -> AwaitHead {
    let scanned = Scanned::new(head);
    let characters = scanned.characters();
    let pairs = characters.iter().zip(characters.iter().skip(1));
    for (start, (before, first)) in (1..).zip(pairs) {
        if scanned.depth(start) != Some(0) || is_word(*before) || !is_word(*first) {
            continue;
        }
        let end = index_where(characters, start, |character| !is_word(character));
        let word: String = characters.iter().take(end).skip(start).collect();
        let is_keyword = AWAIT_KEYWORDS.contains(&word.as_str())
            && scanned
                .last_non_whitespace_before(start)
                .is_some_and(|before| scanned.ends_expression(before))
            && keyword_ends(&scanned, end);
        if !is_keyword {
            continue;
        }
        let has_pattern = scanned.first_non_whitespace_from(end).is_some();
        return AwaitHead {
            promise: 0..scanned.byte(start),
            keyword: Some(scanned.byte(start)..scanned.byte(end)),
            pattern: has_pattern.then(|| scanned.byte(end)..head.len()),
        };
    }
    AwaitHead {
        promise: 0..head.len(),
        keyword: None,
        pattern: None,
    }
}

/// At the end of the head, or before a space and a name, `{` or `[`.
fn keyword_ends(scanned: &Scanned, end: usize) -> bool {
    let Some(next) = scanned.first_non_whitespace_from(end) else {
        return true;
    };
    let character = scanned.characters().get(next);
    next > end && character.is_some_and(|it| is_word(*it) || matches!(it, '{' | '['))
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use super::{await_head_parts, each_parameter_parts};

    fn text(range: Option<Range<usize>>, head: &str) -> Option<&str> {
        range.map(|range| &head[range])
    }

    #[test]
    fn an_each_parameter_ending_in_parentheses_has_them_as_its_key() {
        for (head, pattern, key) in [
            ("item, i (item.id)", "item, i ", "(item.id)"),
            ("item (f(x))", "item ", "(f(x))"),
            ("item (\")\")", "item ", "(\")\")"),
            ("item (/'/.test(item))", "item ", "(/'/.test(item))"),
            (
                "item (/\\/\\//.test(item))",
                "item ",
                "(/\\/\\//.test(item))",
            ),
            (
                "{ a = f(() => { return /\\(/ }) } (a)",
                "{ a = f(() => { return /\\(/ }) } ",
                "(a)",
            ),
            ("/[ /(/] (a)", "/[ /(/] ", "(a)"),
        ] {
            let parts = each_parameter_parts(head);

            assert_eq!(text(Some(parts.pattern), head), Some(pattern), "{head}");
            assert_eq!(text(parts.key, head), Some(key), "{head}");
        }
    }

    #[test]
    fn an_each_parameter_not_ending_in_parentheses_has_no_key() {
        for head in ["{ id, name }", "[a, b]", "item"] {
            let parts = each_parameter_parts(head);

            assert_eq!(parts.key, None, "{head}");
            assert_eq!(parts.pattern, 0..head.len(), "{head}");
        }
    }

    #[test]
    fn parentheses_with_no_pattern_before_them_are_the_pattern_not_a_key() {
        for head in ["(x)", "  (x) "] {
            let parts = each_parameter_parts(head);

            assert_eq!(parts.key, None, "{head}");
            assert_eq!(parts.pattern, 0..head.len(), "{head}");
        }
    }

    #[test]
    fn an_await_head_splits_at_its_top_level_then_or_catch() {
        for (head, promise, keyword, pattern) in [
            ("load() then value", "load() ", "then", " value"),
            ("p catch e", "p ", "catch", " e"),
            (
                "fetch('a then b') then r",
                "fetch('a then b') ",
                "then",
                " r",
            ),
            ("rows[0]\n  then { id }", "rows[0]\n  ", "then", " { id }"),
            ("p! then v", "p! ", "then", " v"),
            ("i++ then v", "i++ ", "then", " v"),
            (
                "fetch(/'/.source) then r",
                "fetch(/'/.source) ",
                "then",
                " r",
            ),
            ("p /* don't */ then v", "p /* don't */ ", "then", " v"),
            ("p // done\n then v", "p // done\n ", "then", " v"),
            ("load(/\\/\\//) then v", "load(/\\/\\//) ", "then", " v"),
            ("a / b then v", "a / b ", "then", " v"),
            ("f(/\r) / 2 then v", "f(/\r) / 2 ", "then", " v"),
            ("f(/\u{2028}) / 2 then v", "f(/\u{2028}) / 2 ", "then", " v"),
            ("of then v", "of ", "then", " v"),
            ("a + of then v", "a + of ", "then", " v"),
            ("sum(a!/2) + b/2 then v", "sum(a!/2) + b/2 ", "then", " v"),
            (
                "f(i++ / 2) + x / 3 then v",
                "f(i++ / 2) + x / 3 ",
                "then",
                " v",
            ),
            (
                "f({a: 1}/2) + g(1)/3 then v",
                "f({a: 1}/2) + g(1)/3 ",
                "then",
                " v",
            ),
            (
                "typeof /\\/\\//.source then v",
                "typeof /\\/\\//.source ",
                "then",
                " v",
            ),
            ("void /\\/\\// then v", "void /\\/\\// ", "then", " v"),
            ("x / 2 // half\n then v", "x / 2 // half\n ", "then", " v"),
            ("api.new then v", "api.new ", "then", " v"),
            (
                "load() as Promise<Data> then data",
                "load() as Promise<Data> ",
                "then",
                " data",
            ),
            (
                "p satisfies Promise<Map<K, V>>\nthen v",
                "p satisfies Promise<Map<K, V>>\n",
                "then",
                " v",
            ),
            (
                "p as Promise<X[]> then v",
                "p as Promise<X[]> ",
                "then",
                " v",
            ),
            (
                "p as Promise<{ a: 1 }> then v",
                "p as Promise<{ a: 1 }> ",
                "then",
                " v",
            ),
            (
                "p as Promise<'a'> then v",
                "p as Promise<'a'> ",
                "then",
                " v",
            ),
            ("f()then v", "f()", "then", " v"),
            ("'p'catch e", "'p'", "catch", " e"),
            (
                "f(() => { return /\\(/ }) then v",
                "f(() => { return /\\(/ }) ",
                "then",
                " v",
            ),
            (
                "f(() => { throw /\\(/ }) then v",
                "f(() => { throw /\\(/ }) ",
                "then",
                " v",
            ),
            (
                "f(x => { if (a) /\\(/.test(a) }) then v",
                "f(x => { if (a) /\\(/.test(a) }) ",
                "then",
                " v",
            ),
            (
                "f(x => { while (a) /\\(/ }) then v",
                "f(x => { while (a) /\\(/ }) ",
                "then",
                " v",
            ),
            (
                "f(x => { do /\\(/.test(a) }) then v",
                "f(x => { do /\\(/.test(a) }) ",
                "then",
                " v",
            ),
            ("api.if(x) / 2 then v", "api.if(x) / 2 ", "then", " v"),
            ("api.return / 2 then v", "api.return / 2 ", "then", " v"),
            ("🙂 then v", "🙂 ", "then", " v"),
        ] {
            let parts = await_head_parts(head);

            assert_eq!(text(Some(parts.promise), head), Some(promise), "{head}");
            assert_eq!(text(parts.keyword, head), Some(keyword), "{head}");
            assert_eq!(text(parts.pattern, head), Some(pattern), "{head}");
        }
    }

    #[test]
    fn an_await_head_ending_in_its_keyword_has_no_pattern() {
        let parts = await_head_parts("p then");

        assert_eq!(text(parts.keyword, "p then"), Some("then"));
        assert_eq!(parts.pattern, None);
    }

    #[test]
    fn an_await_head_with_no_top_level_keyword_is_all_promise() {
        for head in [
            "p.then(x)",
            "load()",
            "(then)",
            "athen b",
            "ready ? then : other",
            "a || then",
            "f, then",
            "typeof then",
            "void then",
            "await then",
            "new then",
            "x instanceof then",
            "load() then{ id }",
            "a > then",
            "f => then",
        ] {
            let parts = await_head_parts(head);

            assert_eq!(parts.promise, 0..head.len(), "{head}");
            assert_eq!(parts.keyword, None, "{head}");
        }
    }
}
