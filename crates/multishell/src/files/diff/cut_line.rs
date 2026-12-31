//! A line's text as its row draws it: cut to a limit, a tab as spaces, a break as its picture.

use std::ops::Range;

/// A 1 MiB file can be one line; past this a line is cut for drawing.
pub(super) const LINE_CHARACTER_LIMIT: usize = 10_000;
/// A tab at a stop is drawn as spaces, GPUI drawing it as one narrow glyph, and past one as those
/// left to the next.
const TAB_SPACES: &str = "    ";
pub(super) const CUT_MARK: &str = "…";

/// A line cut to the limit, with each character its row draws as other text, so
/// a range found in it can be moved onto the drawn text.
pub(super) struct CutLine<'line> {
    pub(super) text: &'line str,
    redrawn: Vec<Redrawn>,
    whole_length: usize,
}

struct Redrawn {
    source: Range<usize>,
    drawn_start: usize,
    drawn_as: &'static str,
}

impl Redrawn {
    fn drawn_end(&self) -> usize {
        self.drawn_start + self.drawn_as.len()
    }
}

/// A character that would break its line, as a picture; git splits lines at
/// `\n` alone, so these sit inside one row.
fn break_picture(character: char) -> Option<&'static str> {
    Some(match character {
        '\r' => "␍",
        '\u{b}' => "␋",
        '\u{c}' => "␌",
        '\u{85}' => "␤",
        '\u{2028}' => "⏎",
        '\u{2029}' => "¶",
        _ => return None,
    })
}

impl<'line> CutLine<'line> {
    pub(super) fn new(whole: &'line str) -> CutLine<'line> {
        let end = if whole.len() <= LINE_CHARACTER_LIMIT {
            None
        } else {
            whole.char_indices().nth(LINE_CHARACTER_LIMIT)
        };
        let text = end
            .and_then(|(offset, _)| whole.get(..offset))
            .unwrap_or(whole);
        CutLine {
            text,
            redrawn: redrawn_characters(text),
            whole_length: whole.len(),
        }
    }

    fn is_cut(&self) -> bool {
        self.text.len() < self.whole_length
    }

    pub(super) fn is_drawn_as_it_is(&self) -> bool {
        !self.is_cut() && self.redrawn.is_empty()
    }

    pub(super) fn drawn_offset(&self, offset: usize) -> usize {
        let passed = self.redrawn.partition_point(|it| it.source.end <= offset);
        match self.redrawn.get(..passed).and_then(<[Redrawn]>::last) {
            Some(last) => last.drawn_end() + offset - last.source.end,
            None => offset,
        }
    }

    pub(super) fn drawn_range(&self, range: &Range<usize>) -> Range<usize> {
        self.drawn_offset(range.start)..self.drawn_offset(range.end)
    }

    /// `drawn_offset` undone: a place among a tab's spaces goes to the nearer
    /// side of the tab, and one past the cut to the end of the whole line.
    pub(super) fn source_offset(&self, drawn: usize) -> usize {
        let reached = self.redrawn.partition_point(|it| it.drawn_start < drawn);
        let offset = match self.redrawn.get(..reached).and_then(<[Redrawn]>::last) {
            None => drawn,
            Some(last) if drawn < last.drawn_end() => {
                let is_nearer_the_start = (drawn - last.drawn_start) * 2 < last.drawn_as.len();
                return if is_nearer_the_start {
                    last.source.start
                } else {
                    last.source.end
                };
            }
            Some(last) => last.source.end + drawn - last.drawn_end(),
        };
        if offset > self.text.len() {
            self.whole_length
        } else {
            offset
        }
    }

    pub(super) fn drawn_text(&self) -> String {
        let mut drawn = String::with_capacity(self.text.len());
        let mut copied = 0;
        for it in &self.redrawn {
            drawn.push_str(self.text.get(copied..it.source.start).unwrap_or_default());
            drawn.push_str(it.drawn_as);
            copied = it.source.end;
        }
        drawn.push_str(self.text.get(copied..).unwrap_or_default());
        if self.is_cut() {
            drawn.push_str(CUT_MARK);
        }
        drawn
    }
}

fn redrawn_characters(text: &str) -> Vec<Redrawn> {
    let mut redrawn: Vec<Redrawn> = Vec::new();
    let mut column = 0;
    for (offset, character) in text.char_indices() {
        let drawn_as = match character {
            '\t' => TAB_SPACES.get(column % TAB_SPACES.len()..),
            _ => break_picture(character),
        };
        let Some(drawn_as) = drawn_as else {
            column += 1;
            continue;
        };
        let drawn_start = match redrawn.last() {
            Some(last) => last.drawn_end() + offset - last.source.end,
            None => offset,
        };
        redrawn.push(Redrawn {
            source: offset..offset + character.len_utf8(),
            drawn_start,
            drawn_as,
        });
        column += drawn_as.chars().count();
    }
    redrawn
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_is_drawn_as_spaces_to_the_next_stop_and_ranges_move_with_it() {
        let cut = CutLine::new("\tlet\tx");

        assert_eq!(cut.drawn_text(), "    let x");
        assert_eq!(cut.drawn_range(&(1..4)), 4..7);
        assert_eq!(cut.drawn_offset(5), 8);
    }
}
