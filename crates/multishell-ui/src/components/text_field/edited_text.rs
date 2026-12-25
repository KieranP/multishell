//! A field's text and selection, and what each key does to them. Offsets
//! are UTF-8 bytes; the input system's UTF-16 converts at its edge.

use std::ops::Range;

use multishell_core::shared::text::{byte_at_utf16, utf16_length};
use unicode_segmentation::UnicodeSegmentation;

use crate::selection_keys::{KEEPS_SELECTION_TO_AN_END, next_word_end, previous_word_start};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EditedText {
    text: String,
    selection: Range<usize>,
    /// Whether the caret is at the selection's start, as after Shift+Left.
    is_reversed: bool,
    /// Text an input method is still composing, drawn underlined.
    marked: Option<Range<usize>>,
    /// A multi-line field's; one line turns a break into a space.
    keeps_line_breaks: bool,
}

/// The range selected and whether the caret is at its start.
pub(crate) type Selection = (Range<usize>, bool);

impl EditedText {
    /// Opens with every character selected, as a field the app focuses does,
    /// so typing replaces the name and an arrow keeps it.
    pub(crate) fn new(initial: &str) -> EditedText {
        EditedText {
            text: initial.to_owned(),
            selection: 0..initial.len(),
            is_reversed: false,
            marked: None,
            keeps_line_breaks: false,
        }
    }

    pub(crate) fn keeping_line_breaks(mut self) -> EditedText {
        self.keeps_line_breaks = true;
        self.reset(&self.text.clone());
        self
    }

    /// Holds `text` instead, all of it selected, as `new` opens.
    pub(crate) fn reset(&mut self, text: &str) {
        let text = self.fitted(text);
        self.selection = 0..text.len();
        self.text = text;
        self.is_reversed = false;
        self.marked = None;
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn selection(&self) -> Range<usize> {
        self.selection.clone()
    }

    pub(crate) fn is_reversed(&self) -> bool {
        self.is_reversed
    }

    pub(crate) fn selection_and_side(&self) -> Selection {
        (self.selection(), self.is_reversed)
    }

    /// `text` as it was once held over `range`, and the selection of the time.
    pub(crate) fn put_back(&mut self, range: Range<usize>, text: &str, selection: Selection) {
        let range = self.clamped(range);
        self.text.replace_range(range, text);
        self.selection = self.clamped(selection.0);
        self.is_reversed = selection.1;
        self.marked = None;
    }

    pub(crate) fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    pub(crate) fn caret(&self) -> usize {
        if self.is_reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    /// The end of the selection that stays put while the caret moves.
    pub(crate) fn still_end(&self) -> usize {
        match self.is_reversed {
            true => self.selection.end,
            false => self.selection.start,
        }
    }

    pub(crate) fn selected_text(&self) -> &str {
        &self.text[self.selection.clone()]
    }

    /// Left collapses a selection to its start, else steps one character.
    pub(crate) fn move_left(&mut self) {
        let to = if self.selection.is_empty() {
            self.previous_boundary(self.caret())
        } else {
            self.selection.start
        };
        self.place_caret(to);
    }

    pub(crate) fn move_right(&mut self) {
        let to = if self.selection.is_empty() {
            self.next_boundary(self.caret())
        } else {
            self.selection.end
        };
        self.place_caret(to);
    }

    pub(crate) fn select_left(&mut self) {
        self.select_to(self.previous_boundary(self.caret()));
    }

    pub(crate) fn select_right(&mut self) {
        self.select_to(self.next_boundary(self.caret()));
    }

    /// Option+Left on macOS, Ctrl+Left elsewhere: to the start of this or
    /// the previous word, past any spaces and marks.
    pub(crate) fn move_word_left(&mut self) {
        let to = if self.selection.is_empty() {
            self.previous_word_start(self.caret())
        } else {
            self.previous_word_start(self.selection.start)
        };
        self.place_caret(to);
    }

    pub(crate) fn move_word_right(&mut self) {
        let to = if self.selection.is_empty() {
            self.next_word_end(self.caret())
        } else {
            self.next_word_end(self.selection.end)
        };
        self.place_caret(to);
    }

    pub(crate) fn select_word_left(&mut self) {
        self.select_to(self.previous_word_start(self.caret()));
    }

    pub(crate) fn select_word_right(&mut self) {
        self.select_to(self.next_word_end(self.caret()));
    }

    pub(crate) fn delete_word_backward(&mut self) {
        if self.selection.is_empty() {
            self.select_to(self.previous_word_start(self.caret()));
        }
        self.replace(None, "");
    }

    pub(crate) fn delete_word_forward(&mut self) {
        if self.selection.is_empty() {
            self.select_to(self.next_word_end(self.caret()));
        }
        self.replace(None, "");
    }

    pub(crate) fn move_to_start(&mut self) {
        self.place_caret(0);
    }

    pub(crate) fn move_to_end(&mut self) {
        self.place_caret(self.text.len());
    }

    /// A paragraph runs between line breaks, however many lines it wraps to.
    pub(crate) fn move_to_paragraph_start(&mut self) {
        self.place_caret(self.paragraph_start(self.selection.start));
    }

    pub(crate) fn move_to_paragraph_end(&mut self) {
        self.place_caret(self.paragraph_end(self.selection.end));
    }

    /// To the start of this paragraph, or of the one before from there.
    pub(crate) fn move_paragraph_backward(&mut self) {
        self.move_left();
        self.move_to_paragraph_start();
    }

    pub(crate) fn move_paragraph_forward(&mut self) {
        self.move_right();
        self.move_to_paragraph_end();
    }

    pub(crate) fn select_to_start(&mut self) {
        self.select_back_to(0);
    }

    pub(crate) fn select_to_end(&mut self) {
        self.select_on_to(self.text.len());
    }

    pub(crate) fn select_to_paragraph_start(&mut self) {
        self.select_back_to(self.paragraph_start(self.selection.start));
    }

    pub(crate) fn select_to_paragraph_end(&mut self) {
        self.select_on_to(self.paragraph_end(self.selection.end));
    }

    pub(crate) fn select_paragraph_backward(&mut self) {
        let before = self.previous_boundary(self.selection.start);
        self.select_back_to(self.paragraph_start(before));
    }

    pub(crate) fn select_paragraph_forward(&mut self) {
        let after = self.next_boundary(self.selection.end);
        self.select_on_to(self.paragraph_end(after));
    }

    fn select_back_to(&mut self, start: usize) {
        if KEEPS_SELECTION_TO_AN_END {
            self.selection.start = start;
            self.is_reversed = true;
        } else {
            self.select_to(start);
        }
    }

    fn select_on_to(&mut self, end: usize) {
        if KEEPS_SELECTION_TO_AN_END {
            self.selection.end = end;
            self.is_reversed = false;
        } else {
            self.select_to(end);
        }
    }

    /// Deletes the selection, else back to the paragraph's start; what went.
    pub(crate) fn delete_to_paragraph_start(&mut self) -> String {
        if self.selection.is_empty() {
            self.select_to(self.paragraph_start(self.caret()));
        }
        self.take_selected()
    }

    /// Deletes the selection, else on to the paragraph's end, else the break
    /// after it; what went.
    pub(crate) fn delete_to_paragraph_end(&mut self) -> String {
        let caret = self.caret();
        if self.selection.is_empty() {
            let end = self.paragraph_end(caret);
            let to = if end > caret {
                end
            } else {
                self.next_boundary(caret)
            };
            self.select_to(to);
        }
        self.take_selected()
    }

    fn take_selected(&mut self) -> String {
        let taken = self.selected_text().to_owned();
        self.replace(None, "");
        taken
    }

    /// Swaps the characters round the caret, which goes past them; at a
    /// paragraph's end, the two before it.
    pub(crate) fn transpose(&mut self) {
        if !self.selection.is_empty() {
            return;
        }
        let caret = self.caret();
        let end = if caret == self.paragraph_end(caret) {
            caret
        } else {
            self.next_boundary(caret)
        };
        let middle = self.previous_boundary(end);
        let start = self.previous_boundary(middle);
        if start < middle {
            let swapped = [&self.text[middle..end], &self.text[start..middle]].concat();
            self.replace(Some(start..end), &swapped);
        }
    }

    pub(crate) fn select_all(&mut self) {
        self.selection = 0..self.text.len();
        self.is_reversed = false;
    }

    /// Deletes the selection, else the character before the caret.
    pub(crate) fn delete_backward(&mut self) {
        if self.selection.is_empty() {
            self.select_to(self.previous_boundary(self.caret()));
        }
        self.replace(None, "");
    }

    pub(crate) fn delete_forward(&mut self) {
        if self.selection.is_empty() {
            self.select_to(self.next_boundary(self.caret()));
        }
        self.replace(None, "");
    }

    /// Puts the caret at `offset`, held to the text and a character boundary.
    pub(crate) fn place_caret(&mut self, offset: usize) {
        let offset = self.boundary_at_or_before(offset);
        self.selection = offset..offset;
        self.is_reversed = false;
    }

    /// Moves the caret end of the selection, the other end staying put.
    pub(crate) fn select_to(&mut self, offset: usize) {
        let offset = self.boundary_at_or_before(offset);
        if self.is_reversed {
            self.selection.start = offset;
        } else {
            self.selection.end = offset;
        }
        if self.selection.end < self.selection.start {
            self.is_reversed = !self.is_reversed;
            self.selection = self.selection.end..self.selection.start;
        }
    }

    /// What a click chose with all that a drag from it has reached, the caret
    /// at the end the drag moves.
    pub(crate) fn select_across(&mut self, clicked: Range<usize>, reached: Range<usize>) {
        self.selection =
            self.clamped(clicked.start.min(reached.start)..clicked.end.max(reached.end));
        self.is_reversed = reached.start < clicked.start;
    }

    /// Typed or pasted text over `range`, else over the composition, else the
    /// selection.
    pub(crate) fn replace(&mut self, range: Option<Range<usize>>, new_text: &str) {
        let range = self.clamped(range.or(self.marked.clone()).unwrap_or(self.selection()));
        let new_text = self.fitted(new_text);
        self.text.replace_range(range.clone(), &new_text);
        let caret = range.start + new_text.len();
        self.selection = caret..caret;
        self.is_reversed = false;
        self.marked = None;
    }

    /// An input method's text still being composed, `selected` within it.
    pub(crate) fn replace_and_mark(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        selected: Option<Range<usize>>,
    ) {
        let range = self.clamped(range.or(self.marked.clone()).unwrap_or(self.selection()));
        let new_text = self.fitted(new_text);
        self.text.replace_range(range.clone(), &new_text);
        let inserted = range.start..range.start + new_text.len();
        self.marked = (!inserted.is_empty()).then(|| inserted.clone());
        self.selection = match selected {
            Some(within) => {
                let start = (inserted.start + within.start).min(inserted.end);
                let end = (inserted.start + within.end).min(inserted.end);
                start..end
            }
            None => inserted.end..inserted.end,
        };
        self.is_reversed = false;
    }

    /// Puts the text through `rewrite`, the caret and selection staying by the
    /// characters they were at. Held back while an input method is composing.
    pub(crate) fn rewrite(&mut self, rewrite: fn(&str) -> String) {
        if self.marked.is_some() {
            return;
        }
        let rewritten_length = |offset: usize| rewrite(&self.text[..offset]).len();
        let selection =
            rewritten_length(self.selection.start)..rewritten_length(self.selection.end);
        self.text = rewrite(&self.text);
        self.selection = self.clamped(selection);
    }

    pub(crate) fn unmark(&mut self) {
        self.marked = None;
    }

    pub(crate) fn set_selection(&mut self, range: Range<usize>) {
        self.selection = self.clamped(range);
        self.is_reversed = false;
    }

    pub(crate) fn offset_to_utf16(&self, offset: usize) -> usize {
        utf16_length(&self.text[..offset.min(self.text.len())])
    }

    pub(crate) fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        byte_at_utf16(&self.text, range.start)..byte_at_utf16(&self.text, range.end)
    }

    pub(crate) fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    /// Every break as `\n`, which the layout splits paragraphs at; on one
    /// line a break becomes a space.
    fn fitted(&self, text: &str) -> String {
        let unified = text.replace("\r\n", "\n").replace('\r', "\n");
        if self.keeps_line_breaks {
            unified
        } else {
            unified.replace('\n', " ")
        }
    }

    fn clamped(&self, range: Range<usize>) -> Range<usize> {
        let end = self.boundary_at_or_before(range.end);
        self.boundary_at_or_before(range.start).min(end)..end
    }

    fn boundary_at_or_before(&self, offset: usize) -> usize {
        let mut offset = offset.min(self.text.len());
        while !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.text
            .grapheme_indices(true)
            .rev()
            .find_map(|(index, _)| (index < offset).then_some(index))
            .unwrap_or(0)
    }

    fn previous_word_start(&self, offset: usize) -> usize {
        previous_word_start(&self.text, offset).unwrap_or(0)
    }

    fn next_word_end(&self, offset: usize) -> usize {
        next_word_end(&self.text, offset).unwrap_or(self.text.len())
    }

    /// The word, run of spaces or mark holding the character at `offset`; past a line's end, the
    /// line's last. An empty field is laid out as its prompt, so `offset` may be past the text.
    pub(crate) fn word_around(&self, offset: usize) -> Range<usize> {
        let offset = self.boundary_at_or_before(offset);
        let line = self.paragraph_start(offset)..self.paragraph_end(offset);
        self.text[line.clone()]
            .split_word_bound_indices()
            .map(|(start, word)| line.start + start..line.start + start + word.len())
            .take_while(|word| word.start <= offset)
            .last()
            .unwrap_or(offset..offset)
    }

    /// With the break that ends it.
    pub(crate) fn paragraph_around(&self, offset: usize) -> Range<usize> {
        let offset = self.boundary_at_or_before(offset);
        let end = self.paragraph_end(offset);
        self.paragraph_start(offset)..(end + 1).min(self.text.len())
    }

    fn paragraph_start(&self, offset: usize) -> usize {
        self.text[..offset].rfind('\n').map_or(0, |at| at + 1)
    }

    fn paragraph_end(&self, offset: usize) -> usize {
        let rest = &self.text[offset..];
        rest.find('\n').map_or(self.text.len(), |at| offset + at)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.text
            .grapheme_indices(true)
            .find_map(|(index, _)| (index > offset).then_some(index))
            .unwrap_or(self.text.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at_end(text: &str) -> EditedText {
        let mut edited = EditedText::new(text);
        edited.move_to_end();
        edited
    }

    #[test]
    fn a_field_opens_with_its_whole_name_selected_so_typing_replaces_it() {
        let mut edited = EditedText::new("Shell");
        assert_eq!(edited.selected_text(), "Shell");
        edited.replace(None, "build");
        assert_eq!(edited.text(), "build");
        assert_eq!(edited.caret(), 5);
    }

    #[test]
    fn an_arrow_collapses_the_selection_to_that_side() {
        let mut edited = EditedText::new("Shell");
        edited.move_left();
        assert_eq!(edited.selection(), 0..0);
        edited.select_all();
        edited.move_right();
        assert_eq!(edited.selection(), 5..5);
    }

    #[test]
    fn backspace_deletes_a_whole_character_and_nothing_at_the_start() {
        let mut edited = at_end("ab👍🏽");
        edited.delete_backward();
        assert_eq!(edited.text(), "ab");
        edited.move_to_start();
        edited.delete_backward();
        assert_eq!(edited.text(), "ab");
    }

    #[test]
    fn delete_removes_the_character_after_the_caret() {
        let mut edited = EditedText::new("abc");
        edited.move_to_start();
        edited.delete_forward();
        assert_eq!(edited.text(), "bc");
        edited.move_to_end();
        edited.delete_forward();
        assert_eq!(edited.text(), "bc");
    }

    #[test]
    fn shift_arrows_grow_the_selection_from_the_caret_and_can_cross_it() {
        let mut edited = at_end("abcd");
        edited.select_left();
        edited.select_left();
        assert_eq!(edited.selected_text(), "cd");
        assert!(edited.is_reversed());
        edited.place_caret(1);
        edited.select_right();
        assert_eq!(edited.selected_text(), "b");
        edited.select_left();
        edited.select_left();
        assert_eq!(edited.selection(), 0..1);
        assert!(edited.is_reversed());
    }

    #[test]
    fn pasted_lines_become_one() {
        let mut edited = at_end("a");
        edited.replace(None, "b\nc\r\nd");
        assert_eq!(edited.text(), "ab c d");
    }

    #[test]
    fn a_multi_line_field_keeps_each_pasted_break_as_one_newline() {
        let mut edited = EditedText::new("a").keeping_line_breaks();
        edited.move_to_end();
        edited.replace(None, "b\nc\r\nd\re");
        assert_eq!(edited.text(), "ab\nc\nd\ne");
    }

    #[test]
    fn text_reset_in_a_multi_line_field_keeps_its_breaks_and_is_all_selected() {
        let mut edited = EditedText::new("").keeping_line_breaks();
        edited.reset("one\r\ntwo");
        assert_eq!(edited.text(), "one\ntwo");
        assert_eq!(edited.selected_text(), "one\ntwo");
    }

    #[test]
    fn a_composition_replaces_itself_until_it_is_committed() {
        let mut edited = at_end("a");
        edited.replace_and_mark(None, "ka", Some(2..2));
        assert_eq!(edited.marked(), Some(1..3));
        edited.replace_and_mark(None, "か", None);
        assert_eq!(edited.text(), "aか");
        edited.replace(None, "家");
        assert_eq!(edited.text(), "a家");
        assert_eq!(edited.marked(), None);
        assert_eq!(edited.caret(), "a家".len());
    }

    #[test]
    fn input_system_offsets_convert_through_utf16() {
        let edited = EditedText::new("a😀b");
        assert_eq!(edited.offset_to_utf16(5), 3);
        assert_eq!(byte_at_utf16(&edited.text, 3), 5);
        assert_eq!(edited.range_from_utf16(&(1..3)), 1..5);
    }

    #[test]
    fn a_word_move_skips_the_spaces_and_marks_before_the_next_word() {
        let mut edited = at_end("fix the  login-v2 bug");
        edited.move_word_left();
        assert_eq!(edited.caret(), "fix the  login-v2 ".len());
        edited.move_word_left();
        assert_eq!(edited.caret(), "fix the  login-".len());
        edited.move_word_left();
        assert_eq!(edited.caret(), "fix the  ".len());
        edited.move_to_start();
        edited.move_word_right();
        assert_eq!(edited.caret(), "fix".len());
        edited.move_word_right();
        assert_eq!(edited.caret(), "fix the".len());
        edited.place_caret(1);
        edited.move_word_left();
        assert_eq!(edited.caret(), 0);
    }

    #[test]
    fn a_word_selection_grows_from_the_caret_and_a_word_delete_takes_the_whole_word() {
        let mut edited = at_end("feat tabs");
        edited.select_word_left();
        assert_eq!(edited.selected_text(), "tabs");
        edited.move_to_end();
        edited.delete_word_backward();
        assert_eq!(edited.text(), "feat ");
        edited.move_to_start();
        edited.delete_word_forward();
        assert_eq!(edited.text(), " ");
    }

    #[test]
    fn an_offset_inside_a_character_or_past_the_end_is_held_to_one_before_it() {
        let mut edited = EditedText::new("é!");
        edited.place_caret(1);
        assert_eq!(edited.caret(), 0);
        edited.set_selection(1..99);
        assert_eq!(edited.selection(), 0..3);
    }
}
