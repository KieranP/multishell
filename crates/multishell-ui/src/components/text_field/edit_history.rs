//! A field's undo and redo steps. A word typed, a run of deletions, a paste and
//! an input method's phrase are each one step, as is what `rewrite` makes of it.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use super::edited_text::{EditedText, Selection};

#[derive(Debug, Default)]
pub(super) struct EditHistory {
    done: Vec<EditStep>,
    undone: Vec<EditStep>,
    /// Whether the next keystroke may join the last step, which a moved caret ends.
    is_run_open: bool,
    /// The text before the phrase an input method is composing.
    before_composing: Option<EditedText>,
}

/// `removed` at `at` gave way to `inserted`; only these are kept, not the text.
#[derive(Debug)]
struct EditStep {
    at: usize,
    removed: String,
    inserted: String,
    before: Selection,
    after: Selection,
}

impl EditHistory {
    pub(super) fn record(&mut self, before: &EditedText, after: &EditedText) {
        if after.marked().is_some() {
            self.before_composing.get_or_insert_with(|| before.clone());
            return;
        }
        let composed_over = self.before_composing.take();
        let before = composed_over.as_ref().unwrap_or(before);
        if before.text() == after.text() {
            self.is_run_open &= before.selection() == after.selection();
            return;
        }
        let step = EditStep::between(before, after);
        self.undone.clear();
        let is_keystroke = step.is_keystroke();
        match self.done.last_mut() {
            Some(last) if self.is_run_open && is_keystroke && last.is_continued_by(&step) => {
                last.take_in(step);
            }
            _ => self.done.push(step),
        }
        self.is_run_open = is_keystroke;
    }

    /// Undo waits while an input method is composing, its phrase being no step yet.
    pub(super) fn can_undo(&self) -> bool {
        !self.done.is_empty() && self.before_composing.is_none()
    }

    pub(super) fn can_redo(&self) -> bool {
        !self.undone.is_empty() && self.before_composing.is_none()
    }

    pub(super) fn undo(&mut self, edited: &mut EditedText) {
        if !self.can_undo() {
            return;
        }
        if let Some(step) = self.done.pop() {
            let inserted = step.at..step.at + step.inserted.len();
            edited.put_back(inserted, &step.removed, step.before.clone());
            self.undone.push(step);
            self.is_run_open = false;
        }
    }

    pub(super) fn redo(&mut self, edited: &mut EditedText) {
        if !self.can_redo() {
            return;
        }
        if let Some(step) = self.undone.pop() {
            let removed = step.at..step.at + step.removed.len();
            edited.put_back(removed, &step.inserted, step.after.clone());
            self.done.push(step);
            self.is_run_open = false;
        }
    }
}

impl EditStep {
    fn between(before: &EditedText, after: &EditedText) -> EditStep {
        let (removed, inserted) = changed_ranges(before.text(), after.text(), after.caret());
        EditStep {
            at: removed.start,
            removed: before.text_in(removed).to_owned(),
            inserted: after.text_in(inserted).to_owned(),
            before: before.selection_and_side(),
            after: after.selection_and_side(),
        }
    }

    /// One character typed, over a selection or not, or text deleted.
    fn is_keystroke(&self) -> bool {
        self.inserted != "\n" && self.inserted.graphemes(true).nth(1).is_none()
    }

    fn is_continued_by(&self, next: &EditStep) -> bool {
        match (self.inserted.is_empty(), next.inserted.is_empty()) {
            (false, false) => {
                let starts_a_word = self.inserted.ends_with(char::is_whitespace)
                    && !next.inserted.starts_with(char::is_whitespace);
                next.removed.is_empty()
                    && next.at == self.at + self.inserted.len()
                    && !starts_a_word
            }
            (true, true) => next.at == self.at || next.at + next.removed.len() == self.at,
            _ => false,
        }
    }

    fn take_in(&mut self, next: EditStep) {
        self.inserted.push_str(&next.inserted);
        if next.at < self.at {
            self.removed.insert_str(0, &next.removed);
            self.at = next.at;
        } else {
            self.removed.push_str(&next.removed);
        }
        self.after = next.after;
    }
}

/// What of `before` went and what of `after` came. The edit ends at the caret,
/// which places one in a run of the same character.
fn changed_ranges(before: &str, after: &str, caret: usize) -> (Range<usize>, Range<usize>) {
    let after_caret = after.get(caret..).unwrap_or_default();
    let kept_after: usize = before
        .chars()
        .rev()
        .zip(after_caret.chars().rev())
        .take_while(|(old, new)| old == new)
        .map(|(_, new)| new.len_utf8())
        .sum();
    let (old, _) = before.split_at(before.len() - kept_after);
    let (new, _) = after.split_at(after.len() - kept_after);
    let kept_before: usize = old
        .chars()
        .zip(new.chars())
        .take_while(|(old, new)| old == new)
        .map(|(_, new)| new.len_utf8())
        .sum();
    (kept_before..old.len(), kept_before..new.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Field {
        edited: Option<EditedText>,
        history: EditHistory,
    }

    impl Field {
        fn holding(text: &str) -> Field {
            let mut edited = EditedText::new("").keeping_line_breaks();
            edited.reset(text);
            edited.move_to_end();
            Field {
                edited: Some(edited),
                history: EditHistory::default(),
            }
        }

        fn edit(&mut self, change: impl FnOnce(&mut EditedText)) {
            let edited = self.edited.as_mut().unwrap();
            let before = edited.clone();
            change(edited);
            self.history.record(&before, edited);
        }

        fn type_text(&mut self, text: &str) {
            for character in text.graphemes(true) {
                self.edit(|edited| edited.replace(None, character));
            }
        }

        fn text(&self) -> &str {
            self.edited.as_ref().unwrap().text()
        }

        /// The text after each undo until none is left, then after each redo.
        fn undone_then_redone(&mut self) -> (Vec<String>, Vec<String>) {
            let (mut undone, mut redone) = (Vec::new(), Vec::new());
            while self.history.can_undo() {
                self.history.undo(self.edited.as_mut().unwrap());
                undone.push(self.text().to_owned());
            }
            while self.history.can_redo() {
                self.history.redo(self.edited.as_mut().unwrap());
                redone.push(self.text().to_owned());
            }
            (undone, redone)
        }
    }

    fn composed(field: &mut Field, phrases: &[&str], committed: &str) {
        for phrase in phrases {
            field.edit(|edited| edited.replace_and_mark(None, phrase, None));
            assert!(!field.history.can_undo());
        }
        field.edit(|edited| edited.replace(None, committed));
    }

    #[test]
    fn each_word_typed_is_one_step_and_so_is_a_run_of_deletions() {
        let mut field = Field::holding("");
        field.type_text("aab cd");
        for _ in 0..3 {
            field.edit(EditedText::delete_backward);
        }

        let (undone, redone) = field.undone_then_redone();

        assert_eq!(undone, ["aab cd", "aab ", ""]);
        assert_eq!(redone, ["aab ", "aab cd", "aab"]);
    }

    #[test]
    fn a_moved_caret_a_line_break_and_a_paste_each_start_a_step() {
        let mut field = Field::holding("");
        field.type_text("ad");
        field.edit(EditedText::move_left);
        field.type_text("bc");
        field.edit(EditedText::move_to_end);
        field.type_text("\n");
        field.type_text("e");
        field.edit(|edited| edited.replace(None, "fg"));
        field.type_text("h");

        let (undone, _) = field.undone_then_redone();

        let steps = ["abcd\nefg", "abcd\ne", "abcd\n", "abcd", "ad", ""];
        assert_eq!(undone, steps);
    }

    #[test]
    fn undo_brings_back_what_typing_replaced_selected_as_it_was_and_redo_the_caret() {
        let mut field = Field::holding("née one");
        field.edit(|edited| edited.set_selection(0.."née".len()));
        field.type_text("wée");

        let edited = field.edited.as_mut().unwrap();
        field.history.undo(edited);
        assert_eq!((edited.text(), edited.selected_text()), ("née one", "née"));

        field.history.redo(edited);
        assert_eq!((edited.text(), edited.caret()), ("wée one", "wée".len()));
    }

    #[test]
    fn deleting_forward_and_back_from_one_place_is_one_step() {
        let mut field = Field::holding("abcd");
        field.edit(|edited| edited.place_caret(2));
        field.edit(EditedText::delete_forward);
        field.edit(EditedText::delete_backward);
        field.edit(EditedText::delete_forward);
        assert_eq!(field.text(), "a");
        assert_eq!(field.undone_then_redone().0, ["abcd"]);
    }

    #[test]
    fn a_phrase_an_input_method_composed_is_one_step_and_a_dropped_one_is_none() {
        let mut field = Field::holding("a");
        composed(&mut field, &["n", "に", "にほ"], "日本");
        assert_eq!(field.text(), "a日本");
        composed(&mut field, &["k", "き"], "");

        assert_eq!(field.undone_then_redone().0, ["a"]);
    }

    #[test]
    fn an_edit_after_an_undo_leaves_nothing_to_redo() {
        let mut field = Field::holding("");
        field.type_text("one two");
        field.history.undo(field.edited.as_mut().unwrap());
        field.type_text("six");
        assert!(!field.history.can_redo());
        assert_eq!(field.undone_then_redone().0, ["one ", ""]);
    }
}
