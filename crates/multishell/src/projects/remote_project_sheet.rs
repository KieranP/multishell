//! The New Remote Project sheet: a host as ssh names it and a repository's
//! absolute path there. See docs/design/remote-hosts.md.

use std::path::PathBuf;

use gpui::{
    AsyncApp, Context, Entity, EventEmitter, FocusHandle, Focusable, ScrollHandle, Subscription,
    Window, actions, div, prelude::*, px,
};
use multishell_core::model::project::{HostName, typed_host_name, typed_path_on_host};
use multishell_platform::is_keyboard_navigation_on;
use multishell_ui::components::sheet::{
    button_row, field_box, progress_note, recolor_fields_with_window, sheet_button,
    sheet_field_colors, sheet_frame, sheet_rows, sheet_theme,
};
use multishell_ui::components::sheet_form::{form_row, sheet_form};
use multishell_ui::components::system_button::SystemButtonStyle::{Disabled, Plain, Prominent};
use multishell_ui::components::tab_stepping;
use multishell_ui::components::text_field::{TextField, TextFieldEvent};
use multishell_ui::fonts::MONOSPACED_FAMILY;
use multishell_ui::key_binding::{Shortcut, cancel_shortcuts};

use crate::dialogs::alerts::alert_in_main_window;
use crate::words::t;
use crate::workspace::SheetClosed;

/// Fixed, or each field would start where its own label ends.
const FIELD_WIDTH: f32 = 330.0;

pub(crate) const KEY_CONTEXT: &str = "RemoteProjectSheet";

actions!(remote_project_sheet, [Add, Cancel]);

/// The sheet's own keys, for when neither of its fields has the keyboard.
pub(crate) fn shortcuts() -> Vec<Shortcut> {
    let mut shortcuts = cancel_shortcuts(Cancel);
    shortcuts.push(("enter", Box::new(Add)));
    shortcuts.extend(tab_stepping::shortcuts());
    shortcuts
}

pub(crate) struct RemoteProjectSheet {
    host_field: Entity<TextField>,
    path_field: Entity<TextField>,
    host: String,
    path: String,
    adding_on: Option<HostName>,
    /// Has the keyboard once Add, greyed as it is pressed, cannot.
    keyboard_rest: FocusHandle,
    rows_scroll: ScrollHandle,
    _events: [Subscription; 4],
}

impl EventEmitter<SheetClosed> for RemoteProjectSheet {}

impl RemoteProjectSheet {
    pub(crate) fn title() -> String {
        t!("sheet-new-remote-project")
    }

    pub(crate) fn new(window: &mut Window, cx: &mut Context<RemoteProjectSheet>) -> Self {
        let colors = sheet_field_colors(sheet_theme(window, cx));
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
                TextFieldEvent::Commit(_) => sheet
                    .path_field
                    .update(cx, |field, cx| field.take_keyboard(window, cx)),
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
            recolor_fields_with_window(vec![host_field.clone(), path_field.clone()], window, cx);
        let button_gone = cx.on_focus_lost(window, |sheet, window, cx| {
            if is_keyboard_navigation_on() {
                tab_stepping::rest_keyboard_on(&sheet.keyboard_rest, window, cx);
            }
        });
        RemoteProjectSheet {
            host_field,
            path_field,
            host: String::new(),
            path: String::new(),
            adding_on: None,
            keyboard_rest: cx.focus_handle(),
            rows_scroll: ScrollHandle::new(),
            _events: [host_events, path_events, recolors, button_gone],
        }
    }

    /// The host and path to add, `None` where Add is greyed.
    fn addable_project(&self) -> Option<(HostName, String)> {
        if self.adding_on.is_some() {
            return None;
        }
        typed_host_name(&self.host).zip(typed_path_on_host(&self.path))
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<RemoteProjectSheet>) {
        let Some((host, path)) = self.addable_project() else {
            return;
        };
        let adding = super::add_project(PathBuf::from(&path), Some(host.clone()), cx);
        self.adding_on = Some(host.clone());
        cx.spawn_in(window, async move |sheet, cx| {
            let added = adding.await;
            let _cancelled = sheet.update(cx, |sheet, cx| {
                sheet.adding_on = None;
                if added.is_ok() {
                    cx.emit(SheetClosed);
                }
                cx.notify();
            });
            // Apart from the sheet, which a Cancel has taken down, and its window, maybe closed.
            if let Err(refusal) = added {
                let words = super::not_added_alert(&refusal, &path, Some(&host));
                let app: &mut AsyncApp = cx;
                app.update(|cx| alert_in_main_window(&words, cx));
            }
        })
        .detach();
        cx.notify();
    }

    /// Leaves an add under way to finish on its own, its failure told in the window.
    fn cancel(&mut self, cx: &mut Context<RemoteProjectSheet>) {
        cx.emit(SheetClosed);
    }
}

impl Render for RemoteProjectSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = sheet_theme(window, cx);
        let button = |id, label, style| sheet_button(id, label, style, theme, window);
        let cancel = button("sheet-cancel", t!("action-cancel"), Plain)
            .on_click(cx.listener(|sheet, _, _, cx| sheet.cancel(cx)));
        let add_style = match self.addable_project() {
            Some(_) => Prominent,
            None => Disabled,
        };
        let add = button("sheet-add", t!("sheet-add-project"), add_style)
            .on_click(cx.listener(|sheet, _, window, cx| sheet.add(window, cx)));
        let progress = self
            .adding_on
            .as_deref()
            .map(|host| progress_note(t!("sheet-adding-on", host = host), theme));
        let row = |selector: &'static str, label: String, field: &Entity<TextField>| {
            let field = field_box(field, theme).font_family(MONOSPACED_FAMILY);
            let field = div()
                .flex()
                .w(px(FIELD_WIDTH))
                .max_w_full()
                .child(field)
                .debug_selector(|| selector.to_owned());
            form_row(label, field).into_any_element()
        };
        let rows = vec![
            row("sheet-host", t!("sheet-host"), &self.host_field),
            row("sheet-path", t!("sheet-path"), &self.path_field),
        ];
        sheet_frame(
            RemoteProjectSheet::title(),
            t!("sheet-remote-project-note"),
            sheet_rows(
                vec![sheet_form(vec![rows], theme).into_any_element()],
                &self.rows_scroll,
                |_, _| {},
                theme,
                window,
                cx,
            ),
            button_row(progress).child(cancel).child(add),
            theme,
        )
        .key_context(KEY_CONTEXT)
        .on_action(cx.listener(|sheet, _: &Add, window, cx| sheet.add(window, cx)))
        .on_action(cx.listener(|sheet, _: &Cancel, _, cx| sheet.cancel(cx)))
        .map(tab_stepping::stepping_on_tab)
        // Apart from the frame, where a click beside a field would take its keyboard.
        .child(div().absolute().track_focus(&self.keyboard_rest))
    }
}

#[cfg(test)]
mod tests {
    use multishell_ui::nodes_for_test::SpokenNodes;

    use super::*;
    use crate::workspace::tests::{store_with_one_project, window_over};

    #[cfg(target_os = "macos")]
    #[test]
    fn cmd_period_closes_the_sheet_from_a_field_and_from_none() {
        use std::cell::Cell;
        use std::rc::Rc;

        use gpui::{TestAppContext, VisualTestContext};
        use multishell_core::model::settings::{ShortcutOverrides, ShortcutPlatform};

        for has_field in [true, false] {
            let mut cx = TestAppContext::single();
            let shortcuts = ShortcutOverrides::on(ShortcutPlatform::Mac);
            cx.update(|cx| crate::key_bindings::bind_keys(&shortcuts, &[], cx));
            let window = cx.add_window(RemoteProjectSheet::new);
            let closed = Rc::new(Cell::new(false));
            let seen = closed.clone();
            let _closing = cx.update(|cx| {
                let sheet = window.entity(cx).unwrap();
                cx.subscribe(&sheet, move |_, _: &SheetClosed, _| {
                    seen.set(true);
                })
            });
            window
                .update(&mut cx, |sheet, window, cx| {
                    window.activate_window();
                    if !has_field {
                        window.focus(&sheet.keyboard_rest, cx);
                    }
                })
                .unwrap();
            let mut cx = VisualTestContext::from_window(window.into(), &cx);
            cx.run_until_parked();

            cx.simulate_keystrokes("cmd-.");

            assert!(closed.get(), "from a field: {has_field}");
        }
    }

    /// Adding over a workspace window, with no daemon behind it that could reach a host.
    fn adding_on_a_host() -> (
        tempfile::TempDir,
        gpui::VisualTestContext,
        Entity<RemoteProjectSheet>,
    ) {
        let (folder, store) = store_with_one_project();
        let (cx, window) = window_over(store);
        let mut cx = gpui::VisualTestContext::from_window(window.into(), &cx);
        let sheet = cx.update(|window, cx| cx.new(|cx| RemoteProjectSheet::new(window, cx)));
        cx.update(|window, cx| {
            sheet.update(cx, |sheet, cx| {
                sheet.host = "box".to_owned();
                sheet.path = "/srv/widgets".to_owned();
                sheet.add(window, cx);
            });
        });
        (folder, cx, sheet)
    }

    #[test]
    fn both_fields_keep_their_width_and_start_and_end_level() {
        let mut cx = gpui::TestAppContext::single();
        let (_, cx) = cx.add_window_view(RemoteProjectSheet::new);

        let [host, path] = ["sheet-host", "sheet-path"].map(|it| cx.debug_bounds(it).unwrap());

        assert_eq!((host.left(), host.right()), (path.left(), path.right()));
        assert_eq!(host.size.width, px(FIELD_WIDTH));
    }

    #[test]
    fn the_progress_line_names_the_host_the_add_was_sent_to_whatever_the_field_says_since() {
        let (_folder, mut cx, sent) = adding_on_a_host();
        let sent_to = cx.update(|_, cx| sent.read(cx).adding_on.clone());
        let (sheet, cx) = cx.add_window_view(RemoteProjectSheet::new);

        sheet.update(cx, |sheet, _| {
            sheet.adding_on = sent_to;
            sheet.host = "another".to_owned();
        });

        let spoken = SpokenNodes::of(cx);
        let progress = spoken.values("Label").into_iter();
        let progress: Vec<_> = progress.filter(|it| it.starts_with("Connecting")).collect();
        assert_eq!(progress, [t!("sheet-adding-on", host = "box")]);
    }

    #[test]
    fn an_add_that_fails_once_the_sheet_is_gone_is_still_told() {
        let (_folder, mut cx, sheet) = adding_on_a_host();
        cx.update(|_, cx| sheet.update(cx, |sheet, cx| sheet.cancel(cx)));
        cx.update(|_, _| drop(sheet));

        cx.run_until_parked();

        let (title, _) = cx.pending_prompt().unwrap();
        assert_eq!(title, "Cannot reach box");
    }
}
