//! The menu a right click in a field opens: Cut, Copy and Paste, or Copy alone
//! where the text takes no edit.

use gpui::{AnyElement, Context, MouseDownEvent, Pixels, Point, Window};

use super::pointer_selection::ClickUnit;
use super::{Copy, Cut, Paste, TextField};
use crate::appearance::Appearance;
use crate::clipboard::has_nothing_to_paste;
use crate::components::context_menu::{ContextMenuItem, MenuPlacement, context_menu, dismissing};
use crate::control_words::ControlWords;

type MenuAct = fn(&mut TextField, &mut Window, &mut Context<TextField>);

impl TextField {
    pub(super) fn open_menu(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        window.focus(&self.focus_handle, cx);
        if !self.is_on_selection(event.position) {
            let word = self.reached_by(event.position, ClickUnit::Word);
            self.edit(|edited| edited.set_selection(word), cx);
        }
        self.menu = Some(event.position);
        cx.notify();
    }

    /// By the nearest place for a caret, so half a character past either end is
    /// on it, as in AppKit.
    fn is_on_selection(&self, position: Point<Pixels>) -> bool {
        let selection = self.edited.selection();
        !selection.is_empty()
            && (selection.start..=selection.end).contains(&self.offset_at(position))
    }

    pub(super) fn drawn_menu(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let opened_at = self.menu?;
        Some(context_menu(
            MenuPlacement::At(opened_at),
            self.menu_items(cx),
            self.colors.menu,
            cx.global::<Appearance>().metrics.body_size(),
            dismissing(opened_at, |field: &mut TextField| &mut field.menu, cx),
        ))
    }

    fn menu_items(&self, cx: &Context<Self>) -> Vec<ContextMenuItem> {
        let words = cx.global::<ControlWords>();
        let item = |label: &str, act: MenuAct| {
            ContextMenuItem::new(
                label.to_owned(),
                cx.listener(move |field, _, window, cx| {
                    field.menu = None;
                    act(field, window, cx);
                    cx.notify();
                }),
            )
        };
        let has_selection = !self.edited.selected_text().is_empty();
        let copy = item(&words.copy, |field, window, cx| {
            field.copy(&Copy, window, cx);
        })
        .disabled(!has_selection);
        if self.is_read_only {
            return vec![copy];
        }
        let cut = item(&words.cut, |field, window, cx| {
            field.cut(&Cut, window, cx);
        });
        let paste = item(&words.paste, |field, window, cx| {
            field.paste(&Paste, window, cx);
        });
        vec![
            cut.disabled(!has_selection),
            copy,
            paste.disabled(has_nothing_to_paste(cx)),
        ]
    }
}
