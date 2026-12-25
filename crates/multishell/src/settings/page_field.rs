//! A page's text field beside what the store holds for it, so that a value
//! changed elsewhere shows and one not yet saved is kept.

use gpui::{App, Entity, SharedString, Subscription, prelude::*};
use multishell_ui::components::text_field::{TextField, TextFieldEvent};

use super::window::{FieldCommit, FieldWrite, SettingsView};

pub(super) struct PageField {
    pub(super) field: Entity<TextField>,
    /// As last read, which can differ from what was typed: a list of paths
    /// drops its blank lines.
    stored: String,
    /// `None` for a field written as it is typed in.
    commit: Option<FieldCommit>,
    _subscription: Subscription,
}

impl PageField {
    pub(super) fn written_as_typed(
        id: SharedString,
        field: Entity<TextField>,
        stored: String,
        read: impl Fn(&App) -> String + 'static,
        write: FieldWrite,
        cx: &mut Context<SettingsView>,
    ) -> PageField {
        let subscription = cx.subscribe(&field, move |view, _, event: &TextFieldEvent, cx| {
            let TextFieldEvent::Changed(text) = event else {
                return;
            };
            if view.page_field(&id).is_some_and(|it| it.stored == *text) {
                return;
            }
            write(text, cx);
            let stored = read(cx);
            if let Some(field) = view.page_field(&id) {
                field.stored = stored;
            }
        });
        PageField {
            field,
            stored,
            commit: None,
            _subscription: subscription,
        }
    }

    /// Written on Return or on leaving it.
    pub(super) fn committed(
        id: SharedString,
        field: Entity<TextField>,
        stored: String,
        commit: FieldCommit,
        cx: &mut Context<SettingsView>,
    ) -> PageField {
        let subscription = cx.subscribe(&field, {
            let commit = commit.clone();
            move |view, entity, event: &TextFieldEvent, cx| {
                let TextFieldEvent::Commit(text) = event else {
                    return;
                };
                let shown = commit(text, cx);
                entity.update(cx, |field, cx| field.set_text(&shown, cx));
                if let Some(field) = view.page_field(&id) {
                    field.stored = shown;
                }
            }
        });
        PageField {
            field,
            stored,
            commit: Some(commit),
            _subscription: subscription,
        }
    }

    /// Text not yet saved stays, as does a phrase an input method is composing.
    pub(super) fn follow(&mut self, stored: String, cx: &mut App) {
        if stored == self.stored
            || self.unsaved_text(cx).is_some()
            || self.field.read(cx).is_composing()
        {
            return;
        }
        self.stored = stored;
        self.field
            .update(cx, |field, cx| field.set_text(&self.stored, cx));
    }

    /// For a field going with its page or window, which no blur tells.
    pub(super) fn save_unsaved(&self, cx: &mut App) {
        if let Some(commit) = &self.commit
            && let Some(text) = self.unsaved_text(cx)
        {
            commit(&text, cx);
        }
    }

    fn unsaved_text(&self, cx: &App) -> Option<String> {
        let text = self.field.read(cx).text();
        (self.commit.is_some() && text != self.stored).then(|| text.to_owned())
    }
}
