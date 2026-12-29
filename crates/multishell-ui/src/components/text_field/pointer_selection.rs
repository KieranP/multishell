//! Selecting a field's text with the pointer: by character, word or paragraph, and by a drag.

use std::ops::Range;

use gpui::{Context, MouseDownEvent, MouseMoveEvent, Pixels, Point, Task, Window};

use super::TextField;

/// What each click of a run chooses, and a drag from it goes on by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ClickUnit {
    Character,
    Word,
    Paragraph,
}

/// A press still held: what it chose, which every move keeps selected.
pub(super) struct PointerSelection {
    clicked: Range<usize>,
    unit: ClickUnit,
    /// Where it last was in the window, for the next autoscroll step.
    pub(super) position: Point<Pixels>,
    pub(super) autoscroll: Option<Task<()>>,
}

impl TextField {
    /// From window coordinates, through the scroll, to the text's offset.
    pub(super) fn offset_at(&self, position: Point<Pixels>) -> usize {
        self.reached_by(position, ClickUnit::Character).start
    }

    /// The click is the field's alone: a row holding it would otherwise take
    /// it as its own and move the keyboard away. Stopping it skips GPUI's focus.
    pub(super) fn pointer_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        window.focus(&self.focus_handle, cx);
        let unit = match event.click_count {
            _ if event.modifiers.shift => ClickUnit::Character,
            0 | 1 => ClickUnit::Character,
            2 => ClickUnit::Word,
            _ => ClickUnit::Paragraph,
        };
        let clicked = match event.modifiers.shift {
            true => {
                let still = self.edited.still_end();
                still..still
            }
            false => self.reached_by(event.position, unit),
        };
        self.pointer_selection = Some(PointerSelection {
            clicked,
            unit,
            position: event.position,
            autoscroll: None,
        });
        cx.notify();
        self.select_to_pointer(event.position, cx);
    }

    /// Heard for the whole window, so a drag goes on outside the field.
    pub(super) fn pointer_moved(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_to_pointer(event.position, cx);
        self.scroll_while_held_past_an_edge(event.position, window, cx);
    }

    pub(super) fn select_to_pointer(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(selection) = &self.pointer_selection else {
            return;
        };
        let clicked = selection.clicked.clone();
        let reached = self.reached_by(position, selection.unit);
        self.edit(|edited| edited.select_across(clicked, reached), cx);
    }

    pub(super) fn reached_by(&self, position: Point<Pixels>, unit: ClickUnit) -> Range<usize> {
        let (Some(bounds), Some(layout)) = (self.last_bounds, self.last_layout.as_ref()) else {
            return 0..0;
        };
        let within = position - bounds.origin + self.scroll;
        // An input method can ask between an edit and its draw, the layout then the last text's.
        let in_text = |offset| self.edited.boundary_at_or_before(offset);
        match unit {
            ClickUnit::Character => {
                let offset = in_text(layout.offset_at(within));
                offset..offset
            }
            ClickUnit::Word => self
                .edited
                .word_around(in_text(layout.character_at(within))),
            ClickUnit::Paragraph => self
                .edited
                .paragraph_around(in_text(layout.character_at(within))),
        }
    }
}
