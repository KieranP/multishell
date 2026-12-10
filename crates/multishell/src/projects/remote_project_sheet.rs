//! The New Remote Project sheet: a host as ssh names it and a repository's
//! absolute path there. See Docs/design/remote-hosts.md.

use std::path::PathBuf;

use gpui::{
    App, Context, Entity, EventEmitter, Focusable, PromptLevel, Subscription, Window, prelude::*,
};

use crate::appearance::Appearance;
use crate::components::block_button::{BlockButtonColors, block_button};
use crate::components::sheet::{button_row, field_box, labelled_row, progress_note, sheet_frame};
use crate::components::text_field::{TextField, TextFieldColors, TextFieldEvent};
use crate::hosts::{HostState, Hosts};
use crate::theme::{InterfaceColorKey, InterfaceSection};
use crate::words::t;

pub(crate) enum RemoteProjectSheetEvent {
    Closed,
}

pub(crate) struct RemoteProjectSheet {
    host_field: Entity<TextField>,
    path_field: Entity<TextField>,
    host: String,
    path: String,
    is_adding: bool,
    _events: [Subscription; 2],
}

impl EventEmitter<RemoteProjectSheetEvent> for RemoteProjectSheet {}

/// A host ssh would not read as an option, and a path that needs no folder
/// on this machine to make sense of.
pub(crate) fn can_add(host: &str, path: &str) -> bool {
    let host = host.trim();
    !host.is_empty() && !host.starts_with('-') && path.trim().starts_with('/')
}

impl RemoteProjectSheet {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<RemoteProjectSheet>) -> Self {
        let theme = cx.global::<Appearance>().theme;
        let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
        let colors = TextFieldColors {
            text: color(InterfaceColorKey::FieldText),
            placeholder: color(InterfaceColorKey::FieldTextSecondary),
            selection: color(InterfaceColorKey::SelectionBackground),
        };
        let host_field = cx.new(|cx| {
            TextField::new(colors, window, cx).with_placeholder(t!("sheet-host-prompt").into())
        });
        let path_field = cx.new(|cx| {
            TextField::new(colors, window, cx).with_placeholder(t!("sheet-path-prompt").into())
        });
        window.focus(&host_field.focus_handle(cx), cx);
        let host_events = cx.subscribe_in(&host_field, window, |sheet, _, event, window, cx| {
            match event {
                TextFieldEvent::Changed(text) => sheet.host = text.clone(),
                TextFieldEvent::Commit(_) => window.focus(&sheet.path_field.focus_handle(cx), cx),
                TextFieldEvent::Cancel => sheet.cancel(cx),
            }
            cx.notify();
        });
        let path_events = cx.subscribe_in(&path_field, window, |sheet, _, event, window, cx| {
            match event {
                TextFieldEvent::Changed(text) => sheet.path = text.clone(),
                TextFieldEvent::Commit(_) => sheet.add(window, cx),
                TextFieldEvent::Cancel => sheet.cancel(cx),
            }
            cx.notify();
        });
        RemoteProjectSheet {
            host_field,
            path_field,
            host: String::new(),
            path: String::new(),
            is_adding: false,
            _events: [host_events, path_events],
        }
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<RemoteProjectSheet>) {
        if self.is_adding || !can_add(&self.host, &self.path) {
            return;
        }
        let (host, path) = (self.host.trim().to_owned(), self.path.trim().to_owned());
        let adding = super::add_project(PathBuf::from(&path), Some(host.clone()), cx);
        self.is_adding = true;
        cx.spawn_in(window, async move |sheet, cx| {
            let added = adding.await;
            let _closed = sheet.update_in(cx, |sheet, window, cx| {
                sheet.is_adding = false;
                if added.is_some() {
                    cx.emit(RemoteProjectSheetEvent::Closed);
                } else {
                    say_not_added(&host, &path, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Leaves an add under way to finish on its own.
    fn cancel(&mut self, cx: &mut Context<RemoteProjectSheet>) {
        cx.emit(RemoteProjectSheetEvent::Closed);
    }
}

fn say_not_added(host: &str, path: &str, window: &mut Window, cx: &mut App) {
    let (title, message) = match Hosts::state_of(host, cx) {
        Some(HostState::Unreachable(reason)) => {
            (t!("error-host-unreachable-title", host = host), reason)
        }
        _ => (
            t!("error-not-a-repository-title"),
            t!("error-not-a-repository-on-host", path = path, host = host),
        ),
    };
    let ok = t!("action-ok");
    drop(window.prompt(
        PromptLevel::Critical,
        &title,
        Some(&message),
        &[ok.as_str()],
        cx,
    ));
}

impl Render for RemoteProjectSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Appearance>().theme;
        let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
        let colors = BlockButtonColors {
            background: color(InterfaceColorKey::FieldBackground),
            border: color(InterfaceColorKey::FieldBorder),
            text: color(InterfaceColorKey::TextSecondary),
            hovered_text: color(InterfaceColorKey::Text),
        };
        let cancel = block_button("sheet-cancel", t!("action-cancel"), None, colors)
            .on_click(cx.listener(|sheet, _, _, cx| sheet.cancel(cx)));
        let is_addable = can_add(&self.host, &self.path) && !self.is_adding;
        let add = block_button("sheet-add", t!("sheet-add-project"), None, colors)
            .when(!is_addable, |button| button.opacity(0.5))
            .on_click(cx.listener(|sheet, _, window, cx| sheet.add(window, cx)));
        let progress = self
            .is_adding
            .then(|| progress_note(t!("sheet-adding-on", host = self.host.trim()), theme));
        sheet_frame(
            t!("sheet-new-remote-project"),
            t!("sheet-remote-project-note"),
            theme,
        )
        .child(labelled_row(
            t!("sheet-host"),
            field_box(self.host_field.clone(), theme),
            theme,
        ))
        .child(labelled_row(
            t!("sheet-path"),
            field_box(self.path_field.clone(), theme),
            theme,
        ))
        .child(button_row(progress).child(cancel).child(add))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_waits_for_a_host_ssh_takes_and_an_absolute_path() {
        assert!(can_add("me@build-box", "/srv/widgets"));
        assert!(!can_add("", "/srv/widgets"));
        assert!(!can_add("-oProxyCommand=x", "/srv/widgets"));
        assert!(!can_add("build-box", "src/widgets"));
        assert!(!can_add("build-box", ""));
    }
}
