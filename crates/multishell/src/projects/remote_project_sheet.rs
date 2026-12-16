//! The New Remote Project sheet: a host as ssh names it and a repository's
//! absolute path there. See Docs/design/remote-hosts.md.

use std::path::PathBuf;

use gpui::{
    App, Context, Entity, EventEmitter, Focusable, ScrollHandle, Subscription, Window, prelude::*,
};

use super::ProjectNotAdded;
use crate::alerts::show_alert;
use crate::appearance::MONOSPACED_FAMILY;
use crate::components::block_button::{BlockButtonColors, block_button};
use crate::components::screen_reader::DisabledControl;
use crate::components::sheet::{
    button_row, field_box, labelled_row, progress_note, recolor_fields_with_system,
    sheet_field_colors, sheet_frame, sheet_rows, sheet_theme,
};
use crate::components::text_field::{TextField, TextFieldEvent};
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
    rows_scroll: ScrollHandle,
    _events: [Subscription; 3],
}

impl EventEmitter<RemoteProjectSheetEvent> for RemoteProjectSheet {}

/// A host ssh would not read as an option, and a path that needs no folder
/// on this machine to make sense of.
fn can_add(host: &str, path: &str) -> bool {
    let host = host.trim();
    !host.is_empty() && !host.starts_with('-') && path.trim().starts_with('/')
}

impl RemoteProjectSheet {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<RemoteProjectSheet>) -> Self {
        let colors = sheet_field_colors(sheet_theme(window));
        let host_field = cx.new(|cx| {
            TextField::new(colors, window, cx)
                .with_placeholder(t!("sheet-host-prompt").into())
                .spoken_as(t!("sheet-host"))
        });
        let path_field = cx.new(|cx| {
            TextField::new(colors, window, cx)
                .with_placeholder(t!("sheet-path-prompt").into())
                .spoken_as(t!("sheet-path"))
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
        let recolors =
            recolor_fields_with_system(vec![host_field.clone(), path_field.clone()], window, cx);
        RemoteProjectSheet {
            host_field,
            path_field,
            host: String::new(),
            path: String::new(),
            is_adding: false,
            rows_scroll: ScrollHandle::new(),
            _events: [host_events, path_events, recolors],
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
                match added {
                    Ok(_) => cx.emit(RemoteProjectSheetEvent::Closed),
                    Err(refusal) => say_not_added(&refusal, &host, &path, window, cx),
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

fn say_not_added(
    refusal: &ProjectNotAdded,
    host: &str,
    path: &str,
    window: &mut Window,
    cx: &mut App,
) {
    let (title, message) = super::not_added_alert(refusal, path, Some(host));
    drop(show_alert(&title, &message, window, cx));
}

impl Render for RemoteProjectSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = sheet_theme(window);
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
            .when(!is_addable, |button| {
                button.opacity(0.5).reads_as_disabled()
            })
            .on_click(cx.listener(|sheet, _, window, cx| sheet.add(window, cx)));
        let progress = self
            .is_adding
            .then(|| progress_note(t!("sheet-adding-on", host = self.host.trim()), theme));
        let row = |label: String, field: &Entity<TextField>| {
            let field = field_box(field.clone(), theme).font_family(MONOSPACED_FAMILY);
            labelled_row(label, field, theme).into_any_element()
        };
        sheet_frame(
            t!("sheet-new-remote-project"),
            t!("sheet-remote-project-note"),
            sheet_rows(
                vec![
                    row(t!("sheet-host"), &self.host_field),
                    row(t!("sheet-path"), &self.path_field),
                ],
                &self.rows_scroll,
                |_, _| {},
            ),
            button_row(progress).child(cancel).child(add),
            theme,
        )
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
