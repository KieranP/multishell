//! What the platform's input methods read and write of a text field, counting in UTF-16.

use std::ops::Range;

use gpui::{Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window, px, size};

use super::TextField;
use super::edited_text::EditedText;

impl EntityInputHandler for TextField {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.edited.range_from_utf16(&range);
        actual_range.replace(self.edited.range_to_utf16(&range));
        self.edited.text().get(range).map(str::to_owned)
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.edited.range_to_utf16(&self.edited.selection()),
            reversed: self.edited.is_reversed(),
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.edited.range_from_utf16(&range);
        self.edit(|edited| edited.set_selection(range), cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.edited.text().encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.edited
            .marked()
            .map(|range| self.edited.range_to_utf16(&range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.edit(EditedText::unmark, cx);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|range| self.edited.range_from_utf16(&range));
        self.edit(|edited| edited.replace(range, text), cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|range| self.edited.range_from_utf16(&range));
        // The selection is counted within the new text, in its own UTF-16.
        let selected = selected.map(|range| {
            let within = EditedText::new(text);
            within.range_from_utf16(&range)
        });
        self.edit(|edited| edited.replace_and_mark(range, text, selected), cx);
    }

    /// The first line's part of `range`, where an input method puts its window.
    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let layout = self.last_layout.as_ref()?;
        let range = self.edited.range_from_utf16(&range);
        let origin = bounds.origin - self.scroll;
        let first = layout
            .range_boxes(range.clone())
            .into_iter()
            .next()
            .unwrap_or_else(|| {
                let at = layout.position_of(range.start);
                Bounds::new(at, size(px(0.0), layout.line_height()))
            });
        Some(Bounds::new(first.origin + origin, first.size))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        self.last_bounds?.localize(&position)?;
        Some(self.edited.offset_to_utf16(self.offset_at(position)))
    }
}
