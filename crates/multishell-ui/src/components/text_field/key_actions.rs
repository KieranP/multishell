//! What a field does for each key action it hears.

use gpui::{App, Context, Div, Stateful, Window, prelude::*};

use super::TextField;
use super::edit_history::EditHistory;
use super::edited_text::EditedText;
use super::shortcuts::*;

impl TextField {
    pub(super) fn with_key_actions(
        &self,
        element: Stateful<Div>,
        cx: &Context<TextField>,
    ) -> Stateful<Div> {
        element
            .on_action(cx.listener(Self::commit))
            .on_action(cx.listener(Self::cancel))
            .on_action(|_: &FocusNextField, window, cx| focus_next_field(window, cx))
            .on_action(|_: &FocusPreviousField, window, cx| focus_previous_field(window, cx))
            .on_action(cx.listener(|field, _: &SelectOnArrival, _, cx| field.select_on_arrival(cx)))
            .on_action(edits::<DeleteBackward>(EditedText::delete_backward, cx))
            .on_action(edits::<DeleteForward>(EditedText::delete_forward, cx))
            .on_action(edits::<MoveLeft>(EditedText::move_left, cx))
            .on_action(edits::<MoveRight>(EditedText::move_right, cx))
            .on_action(edits::<SelectLeft>(EditedText::select_left, cx))
            .on_action(edits::<SelectRight>(EditedText::select_right, cx))
            .on_action(edits::<MoveWordLeft>(EditedText::move_word_left, cx))
            .on_action(edits::<MoveWordRight>(EditedText::move_word_right, cx))
            .on_action(edits::<SelectWordLeft>(EditedText::select_word_left, cx))
            .on_action(edits::<SelectWordRight>(EditedText::select_word_right, cx))
            .on_action(edits::<DeleteWordBackward>(
                EditedText::delete_word_backward,
                cx,
            ))
            .on_action(edits::<DeleteWordForward>(
                EditedText::delete_word_forward,
                cx,
            ))
            .on_action(edits::<MoveToStart>(EditedText::move_to_start, cx))
            .on_action(edits::<MoveToEnd>(EditedText::move_to_end, cx))
            .on_action(edits::<SelectToStart>(EditedText::select_to_start, cx))
            .on_action(edits::<SelectToEnd>(EditedText::select_to_end, cx))
            .on_action(edits::<MoveToParagraphStart>(
                EditedText::move_to_paragraph_start,
                cx,
            ))
            .on_action(edits::<MoveToParagraphEnd>(
                EditedText::move_to_paragraph_end,
                cx,
            ))
            .on_action(edits::<SelectToParagraphStart>(
                EditedText::select_to_paragraph_start,
                cx,
            ))
            .on_action(edits::<SelectToParagraphEnd>(
                EditedText::select_to_paragraph_end,
                cx,
            ))
            .on_action(edits::<MoveParagraphBackward>(
                EditedText::move_paragraph_backward,
                cx,
            ))
            .on_action(edits::<MoveParagraphForward>(
                EditedText::move_paragraph_forward,
                cx,
            ))
            .on_action(edits::<SelectParagraphBackward>(
                EditedText::select_paragraph_backward,
                cx,
            ))
            .on_action(edits::<SelectParagraphForward>(
                EditedText::select_paragraph_forward,
                cx,
            ))
            .on_action(edits::<Transpose>(EditedText::transpose, cx))
            .on_action(edits::<SelectAll>(EditedText::select_all, cx))
            .on_action(edits::<InsertLineBreak>(
                |edited| edited.replace(None, "\n"),
                cx,
            ))
            .on_action(edits::<InsertTab>(|edited| edited.replace(None, "\t"), cx))
            .on_action(cx.listener(Self::delete_to_paragraph_start))
            .on_action(cx.listener(Self::delete_to_paragraph_end))
            .on_action(cx.listener(Self::put_back_killed_text))
            .on_action(cx.listener(|field, _: &MoveUp, _, cx| field.move_vertically(-1, false, cx)))
            .on_action(
                cx.listener(|field, _: &MoveDown, _, cx| field.move_vertically(1, false, cx)),
            )
            .on_action(
                cx.listener(|field, _: &SelectUp, _, cx| field.move_vertically(-1, true, cx)),
            )
            .on_action(
                cx.listener(|field, _: &SelectDown, _, cx| field.move_vertically(1, true, cx)),
            )
            .on_action(
                cx.listener(|field, _: &MovePageUp, _, cx| field.move_by_pages(-1, false, cx)),
            )
            .on_action(
                cx.listener(|field, _: &MovePageDown, _, cx| field.move_by_pages(1, false, cx)),
            )
            .on_action(
                cx.listener(|field, _: &SelectPageUp, _, cx| field.move_by_pages(-1, true, cx)),
            )
            .on_action(
                cx.listener(|field, _: &SelectPageDown, _, cx| field.move_by_pages(1, true, cx)),
            )
            .on_action(cx.listener(|field, _: &ScrollPageUp, _, cx| field.scroll_by_pages(-1, cx)))
            .on_action(cx.listener(|field, _: &ScrollPageDown, _, cx| field.scroll_by_pages(1, cx)))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste))
            // Only with a step to take: the Edit menu greys what nothing listens for.
            .when(!self.is_read_only && self.history.can_undo(), |field| {
                field.on_action(
                    cx.listener(|field, _: &Undo, _, cx| field.step_history(EditHistory::undo, cx)),
                )
            })
            .when(!self.is_read_only && self.history.can_redo(), |field| {
                field.on_action(
                    cx.listener(|field, _: &Redo, _, cx| field.step_history(EditHistory::redo, cx)),
                )
            })
    }
}

/// Listens for `A` by making `change`.
fn edits<A: gpui::Action>(
    change: fn(&mut EditedText),
    cx: &Context<TextField>,
) -> impl Fn(&A, &mut Window, &mut App) + use<A> {
    let field = cx.weak_entity();
    move |_: &A, _, cx| {
        let _field_gone = field.update(cx, |field, cx| field.edit(change, cx));
    }
}
