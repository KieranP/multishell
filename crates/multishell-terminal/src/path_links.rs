//! File paths in a pane's text, by the two path branches of Ghostty's
//! `url.zig`, written out as the regex crate has no look-around.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

/// Ends a sentence, so ends no path but the dots of a `.` or `..` in it.
const SENTENCE_PUNCTUATION: [char; 5] = [':', '.', ';', '!', '?'];
const PATH_PUNCTUATION: &str = "-.~:/?#@!$&*+;=%";

static WORD: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^\w$").ok());

/// A line's characters, with what each place needs to know of those around it.
pub(super) struct PathFinder {
    chars: Vec<char>,
    /// Each character's first byte in the line, then the line's length.
    offsets: Vec<usize>,
    /// Where the unbroken run of path characters at each place ends.
    run_ends: RunEnds,
    /// The same for the characters of one folder's name.
    name_ends: RunEnds,
    next_dots: RunEnds,
    words: Vec<bool>,
    /// Every place in a long name asks of the same path after it.
    failed_bodies: HashSet<(usize, bool)>,
    /// Up to here, folder names are known to lead to no variable.
    no_variable_until: usize,
}

impl PathFinder {
    pub(super) fn new(line: &str) -> PathFinder {
        let (mut offsets, chars): (Vec<usize>, Vec<char>) = line.char_indices().unzip();
        offsets.push(line.len());
        let words: Vec<bool> = chars.iter().map(|it| is_word(*it)).collect();
        let places = || words.iter().zip(&chars);
        PathFinder {
            run_ends: RunEnds::of(
                places().map(|(is_word, it)| *is_word || PATH_PUNCTUATION.contains(*it)),
            ),
            name_ends: RunEnds::of(
                places().map(|(is_word, it)| *is_word || matches!(it, '-' | '.')),
            ),
            next_dots: RunEnds::of(chars.iter().map(|it| *it != '.')),
            chars,
            offsets,
            words,
            failed_bodies: HashSet::new(),
            no_variable_until: 0,
        }
    }

    /// The leftmost path that starts within `bytes` of the line; it can end
    /// beyond them.
    pub(super) fn first_starting_in(&mut self, bytes: Range<usize>) -> Option<Range<usize>> {
        let first = self.offsets.partition_point(|it| *it < bytes.start);
        for start in first..self.chars.len() {
            let start_byte = *self.offsets.get(start)?;
            if start_byte >= bytes.end {
                break;
            }
            if let Some(end) = self.rooted_path(start).or_else(|| self.bare_path(start)) {
                return Some(start_byte..*self.offsets.get(end)?);
            }
        }
        None
    }

    fn is(&self, at: usize, wanted: char) -> bool {
        self.chars.get(at) == Some(&wanted)
    }

    fn is_word_at(&self, at: usize) -> bool {
        self.words.get(at) == Some(&true)
    }

    fn follows_a_word(&self, at: usize) -> bool {
        at.checked_sub(1)
            .is_some_and(|before| self.is_word_at(before))
    }

    fn character_before(&self, at: usize) -> Option<char> {
        self.chars.get(at.checked_sub(1)?).copied()
    }

    /// `/`, `./`, `../`, `~/`, `.name/` or `$NAME/`, the last after folders or not.
    fn rooted_path(&mut self, start: usize) -> Option<usize> {
        let body = self
            .prefix_end(start)
            .or_else(|| self.variable_end(start))?;
        self.body_end(body, true)
    }

    fn prefix_end(&self, start: usize) -> Option<usize> {
        match self.chars.get(start)? {
            '.' if self.is(start + 1, '/') => Some(start + 2),
            '.' if self.is(start + 1, '.') && self.is(start + 2, '/') => Some(start + 3),
            '.' if self.is_word_at(start + 1) => {
                let end = self.name_ends.at(start + 1);
                self.is(end, '/').then_some(end + 1)
            }
            '~' => (!self.follows_a_word(start) && self.is(start + 1, '/')).then_some(start + 2),
            '/' => {
                let is_within_a_path = self.follows_a_word(start)
                    || matches!(self.character_before(start), Some('~' | '/'));
                (!is_within_a_path && !self.is(start + 1, '/')).then_some(start + 1)
            }
            _ => None,
        }
    }

    /// Past the slash after a variable's name.
    fn variable_end(&mut self, start: usize) -> Option<usize> {
        if start < self.no_variable_until {
            return None;
        }
        let mut at = start;
        while self.is_word_at(at) {
            let end = self.name_ends.at(at);
            if !self.is(end, '/') {
                self.no_variable_until = end;
                return None;
            }
            at = end + 1;
        }
        self.no_variable_until = at;
        if !self.is(at, '$') || self.follows_a_word(at) {
            return None;
        }
        let is_named = |first: &char| first.is_ascii_alphabetic() || *first == '_';
        if !self.chars.get(at + 1).is_some_and(is_named) {
            return None;
        }
        let end = (at + 1..self.chars.len()).find(|it| !self.is_word_at(*it))?;
        self.is(end, '/').then_some(end + 1)
    }

    /// A folder's name with nothing before it, as in `src/main.rs`. Only a
    /// dot past it tells one from `and/or`.
    fn bare_path(&mut self, start: usize) -> Option<usize> {
        let follows_a_dollar = start > 0 && self.is(start - 1, '$');
        if !self.is_word_at(start) || self.follows_a_word(start) || follows_a_dollar {
            return None;
        }
        if self.next_dots.at(start) + 1 >= self.run_ends.at(start) {
            return None;
        }
        let end = self.name_ends.at(start);
        if !self.is(end, '/') {
            return None;
        }
        self.body_end(end + 1, false)
    }

    /// Where the path whose first folder ends before `start` itself ends.
    fn body_end(&mut self, start: usize, takes_spaces: bool) -> Option<usize> {
        if start >= self.chars.len() || self.failed_bodies.contains(&(start, takes_spaces)) {
            return None;
        }
        let run_end = self.run_ends.at(start);
        if run_end == start {
            return None;
        }
        let has_dot = self.next_dots.at(start) < run_end;
        let first_piece = start..run_end;
        let mut pieces = vec![first_piece];
        while takes_spaces
            && let Some(piece) = pieces
                .last()
                .and_then(|last| self.piece_after_space(last.end, has_dot))
        {
            pieces.push(piece);
        }
        let is_whole_piece = |end: usize, piece: usize| {
            piece == 0 || !has_dot || matches!(self.character_before(end), Some('/' | '.'))
        };
        let end = pieces.iter().enumerate().rev().find_map(|(index, piece)| {
            (piece.start + 1..=piece.end)
                .rev()
                .find(|end| is_whole_piece(*end, index) && self.can_end_at(*end))
        });
        if end.is_none() {
            self.failed_bodies.insert((start, takes_spaces));
        }
        end
    }

    /// What a path goes on with past the space at `space`. One with a dot in
    /// it already takes only what leads to another dot or slash.
    fn piece_after_space(&self, space: usize, has_dot: bool) -> Option<Range<usize>> {
        let goes_on = self.is(space, ' ')
            && !matches!(
                self.character_before(space),
                None | Some(':' | ';' | '!' | '?')
            );
        let start = space + 1;
        if !goes_on || start >= self.chars.len() || self.starts_another_link(start) {
            return None;
        }
        let run = start..self.run_ends.at(start);
        let end = if has_dot {
            let last = run
                .rev()
                .find(|it| self.is(*it, '/') || self.is(*it, '.'))?;
            last + 1
        } else {
            run.end
        };
        (end > start).then_some(start..end)
    }

    fn starts_another_link(&self, at: usize) -> bool {
        let starts_with = |at: usize, text: &str| {
            text.chars()
                .enumerate()
                .all(|(index, wanted)| self.is(at + index, wanted))
        };
        let word_end = (at..self.chars.len())
            .find(|it| !self.is_word_at(*it))
            .unwrap_or(self.chars.len());
        ["/", "./", "../", "~/"]
            .iter()
            .any(|root| starts_with(at, root))
            || word_end > at && starts_with(word_end, "://")
    }

    fn can_end_at(&self, end: usize) -> bool {
        let last = self.character_before(end);
        if !last.is_some_and(|it| SENTENCE_PUNCTUATION.contains(&it)) {
            return true;
        }
        let is_before = |back: usize, wanted: char| end >= back && self.is(end - back, wanted);
        is_before(1, '.')
            && !self.is(end, '.')
            && (is_before(2, '/') || is_before(2, '.') && is_before(3, '/'))
    }
}

fn is_word(character: char) -> bool {
    if character.is_ascii() {
        return character.is_ascii_alphanumeric() || character == '_';
    }
    let mut encoded = [0; 4];
    WORD.as_ref()
        .is_some_and(|word| word.is_match(character.encode_utf8(&mut encoded)))
}

/// Each place's first later place, itself included, that is outside its run.
struct RunEnds(Vec<usize>);

impl RunEnds {
    fn of(are_in_run: impl DoubleEndedIterator<Item = bool> + ExactSizeIterator) -> RunEnds {
        let mut end = are_in_run.len();
        let from_the_last = are_in_run.enumerate().rev().map(|(at, is_in_run)| {
            if !is_in_run {
                end = at;
            }
            end
        });
        let mut ends: Vec<usize> = from_the_last.collect();
        ends.reverse();
        RunEnds(ends)
    }

    /// Past the last place, the line's end.
    fn at(&self, place: usize) -> usize {
        self.0.get(place).copied().unwrap_or(self.0.len())
    }
}

#[cfg(test)]
mod tests {
    use crate::links::link_range;

    /// The leftmost link of the line, as Ghostty's own test searches for it.
    fn first_link(line: &str) -> Option<&str> {
        let mut places = line.char_indices();
        places.find_map(|(at, _)| link_range(line, at).map(|link| &line[link]))
    }

    #[test]
    fn ghosttys_own_cases_for_paths_find_the_same_text() {
        let cases = [
            ("/tmp/test.txt http://www.google.com", "/tmp/test.txt"),
            (
                "/Users/ghostty.user/code/example.py",
                "/Users/ghostty.user/code/example.py",
            ),
            (
                "/Users/ghostty.user/code/../example.py",
                "/Users/ghostty.user/code/../example.py",
            ),
            (
                "/Users/ghostty.user/code/../example.py hello world",
                "/Users/ghostty.user/code/../example.py",
            ),
            ("../example.py", "../example.py"),
            ("../example.py ", "../example.py"),
            ("first time ../example.py contributor ", "../example.py"),
            (
                "[link](/home/user/ghostty.user/example)",
                "/home/user/ghostty.user/example",
            ),
            ("./spaces-end.   ", "./spaces-end"),
            ("./space middle", "./space middle"),
            ("../test folder/file.txt", "../test folder/file.txt"),
            ("/tmp/test folder/file.txt", "/tmp/test folder/file.txt"),
            ("/tmp/test  folder/file.txt", "/tmp/test"),
            (
                "diff --git a/src/font/shaper/harfbuzz.zig b/src/font/shaper/harfbuzz.zig",
                "a/src/font/shaper/harfbuzz.zig",
            ),
            ("/tmp/foo /tmp/bar", "/tmp/foo"),
            ("/tmp/foo.txt /tmp/bar.txt", "/tmp/foo.txt"),
            ("src/config/url.zig", "src/config/url.zig"),
            ("app/folder/file.rb:1", "app/folder/file.rb:1"),
            ("modified:   src/config/url.zig", "src/config/url.zig"),
            (
                "lib/ghostty/terminal.zig:42:10",
                "lib/ghostty/terminal.zig:42:10",
            ),
            ("some-pkg/src/file.txt more text", "some-pkg/src/file.txt"),
            ("src/foo.c,baz.txt", "src/foo.c"),
            ("~/foo/bar.txt", "~/foo/bar.txt"),
            ("open ~/Documents/notes.md please", "~/Documents/notes.md"),
            ("~/.config/ghostty/config", "~/.config/ghostty/config"),
            (
                "directory: ~/src/ghostty-org/ghostty",
                "~/src/ghostty-org/ghostty",
            ),
            ("$HOME/src/config/url.zig", "$HOME/src/config/url.zig"),
            (
                "project dir: $PWD/src/ghostty/main.zig",
                "$PWD/src/ghostty/main.zig",
            ),
            ("foo/$BAR/baz", "foo/$BAR/baz"),
            (".foo/bar/$VAR", ".foo/bar/$VAR"),
            (".config/ghostty/config", ".config/ghostty/config"),
            (
                "loaded from .local/share/ghostty/state.db now",
                ".local/share/ghostty/state.db",
            ),
            ("../some/where", "../some/where"),
            (
                "  - shared/src/foo/SomeItem.m:12, shared/src/",
                "shared/src/foo/SomeItem.m:12",
            ),
            ("foo.local/share", "foo.local/share"),
            ("2024/report.txt", "2024/report.txt"),
            ("./foo bar,baz", "./foo bar"),
            ("/tmp/foo bar,baz", "/tmp/foo bar"),
            (
                "./.config/ghostty: Needs upstream (main)",
                "./.config/ghostty",
            ),
            ("./Downloads: Operation not permitted", "./Downloads"),
            ("See /etc/hosts.", "/etc/hosts"),
            ("Wrote ./out/report.pdf.", "./out/report.pdf"),
            ("Edit src/config/url.zig.", "src/config/url.zig"),
            ("Loading /usr/share/foo...", "/usr/share/foo"),
            (
                "Shift+Cmd+click ~/.config/ghostty/config again.",
                "~/.config/ghostty/config",
            ),
            ("Is it in /etc/hosts?", "/etc/hosts"),
            ("Did you edit src/main.zig?", "src/main.zig"),
            ("Edit ./config.toml!", "./config.toml"),
            ("see /etc/hosts; then reload", "/etc/hosts"),
            ("./foo bar! wow", "./foo bar"),
            ("cd ../..", "../.."),
            ("cd ../../..", "../../.."),
            ("ls /tmp/..", "/tmp/.."),
            ("ls ~/.", "~/."),
        ];
        for (line, expected) in cases {
            assert_eq!(first_link(line), Some(expected), "{line}");
        }
    }

    #[test]
    fn ghosttys_own_cases_for_no_link_find_none() {
        for line in [
            "input/output",
            "foo/bar",
            "$10/bar",
            "$10/$20",
            "$10/bar.txt",
            "foo/bar,baz.txt",
            "foo$BAR/baz.txt",
            "foo~/bar.txt",
            "// foo bar",
            "//foo",
            "see foo/bar.",
            "http://[aaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        ] {
            assert_eq!(first_link(line), None, "{line}");
        }
    }

    #[test]
    fn a_slash_with_a_space_after_it_starts_no_path() {
        assert_eq!(first_link("./ a"), None);
        assert_eq!(first_link("a / b/c.d"), Some("b/c.d"));
    }

    #[test]
    fn a_path_going_on_past_a_space_is_found_where_a_bare_one_failed_before_it() {
        assert_eq!(first_link("12./::.. ..x/"), Some("./::.. ..x/"));
    }

    #[test]
    fn each_path_of_a_line_is_found_from_any_place_in_it() {
        let line = "diff --git a/src/url.rs b/src/url.rs";
        let found = |text: &str| line.rfind(text).and_then(|at| link_range(line, at));
        assert_eq!(found("a/src"), Some(11..23));
        assert_eq!(found("b/src"), Some(24..36));
        assert_eq!(link_range(line, 22), Some(11..23));
        assert_eq!(link_range(line, 35), Some(24..36));
        assert_eq!(link_range(line, 23), None);
    }

    #[test]
    fn a_path_and_a_web_link_on_one_line_are_each_their_own() {
        let line = "/tmp/test.txt http://www.google.com src/a.rs";
        let at = |index| link_range(line, index).map(|link| &line[link]);
        assert_eq!(at(3), Some("/tmp/test.txt"));
        assert_eq!(at(20), Some("http://www.google.com"));
        assert_eq!(at(40), Some("src/a.rs"));
    }

    #[test]
    fn letters_of_any_script_are_part_of_a_path() {
        let line = "見る: ソース/メイン.rs: é/a\u{301}.c";
        let first = line.find("ソース").unwrap();
        let second = line.find('é').unwrap();
        assert_eq!(&line[link_range(line, first).unwrap()], "ソース/メイン.rs");
        assert_eq!(&line[link_range(line, second).unwrap()], "é/a\u{301}.c");
    }
}
