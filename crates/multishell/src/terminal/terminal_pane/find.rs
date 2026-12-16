//! The pane's own find bar over its terminal, whose text outlives a close.
//! See Docs/design/terminals/find.md.

use std::time::Duration;

use gpui::{
    Action, Context, Entity, Focusable, IntoElement, OperatingSystem, Subscription, Task, Window,
};
use multishell_core::model::settings::ShortcutCommand;
use multishell_core::shared::cycle_direction::CycleDirection;

use super::TerminalPane;
use crate::app::log_error;
use crate::components::text_field::{TextField, TextFieldEvent};
use crate::find::{
    CloseFind, FindBarReport, FindNext, FindPrevious, OpenFind, find_field_colors, find_overlay,
    match_count_label, new_find_field, taken_once,
};
use crate::menus::command_keys;

/// Around the pane and its find bar, so a find key acts on the pane that
/// holds the keyboard either way.
pub(crate) const FIND_KEY_CONTEXT: &str = "TerminalPane";
pub(crate) const FIND_FIELD_KEY_CONTEXT: &str = "TerminalPane > TextField";

/// What a search may hold the main thread for, a quarter of a 60 Hz frame.
const SEARCH_SLICE: Duration = Duration::from_millis(4);
const BETWEEN_SLICES: Duration = Duration::from_millis(4);

pub(super) struct PaneFind {
    field: Option<Entity<TextField>>,
    text: String,
    taken_text: Option<String>,
    /// Reads on through a scrollback too long for one slice.
    searching: Option<Task<()>>,
    pub(super) slice: Duration,
    _field_events: Vec<Subscription>,
}

impl Default for PaneFind {
    fn default() -> PaneFind {
        PaneFind {
            field: None,
            text: String::new(),
            taken_text: None,
            searching: None,
            slice: SEARCH_SLICE,
            _field_events: Vec::new(),
        }
    }
}

/// The menus' own keys for them. Off macOS Close Find has none: Escape in the
/// field closes it.
pub(crate) fn find_shortcuts(os: OperatingSystem) -> Vec<(String, Box<dyn Action>)> {
    let finds: [(ShortcutCommand, Box<dyn Action>); 4] = [
        (ShortcutCommand::Find, Box::new(OpenFind)),
        (ShortcutCommand::FindNext, Box::new(FindNext)),
        (ShortcutCommand::FindPrevious, Box::new(FindPrevious)),
        (ShortcutCommand::CloseFind, Box::new(CloseFind)),
    ];
    finds
        .into_iter()
        .filter_map(|(command, action)| Some((command_keys(command, os)?, action)))
        .collect()
}

/// The engine matches within a line, so only a selection on one can be found.
fn findable(selected: &str) -> Option<&str> {
    let text = selected.trim_end();
    (!text.is_empty() && !text.contains(['\n', '\r'])).then_some(text)
}

impl TerminalPane {
    /// Cmd+F: the selected text the first time it is asked from the pane,
    /// else the text found last.
    pub(crate) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_from_pane = self.focus_handle.is_focused(window);
        let selected = is_from_pane
            .then(|| self.screen.as_ref()?.selected_text())
            .flatten()
            .and_then(|text| findable(&text).map(str::to_owned));
        let taken = if is_from_pane {
            taken_once(selected, &mut self.find.taken_text)
        } else {
            None
        };
        let text = taken.unwrap_or_else(|| self.find.text.clone());
        self.show_find_text(&text, window, cx);
        if let Some(field) = &self.find.field {
            window.focus(&field.focus_handle(cx), cx);
        }
    }

    /// As text typed into the bar, which opens if down; the keyboard stays
    /// where it is.
    pub(crate) fn show_find_text(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was_up = self.find.field.is_some();
        let has_changed = text != self.find.text;
        self.find.text = text.to_owned();
        let field = self.find_field(window, cx);
        if field.read(cx).text() != text {
            field.update(cx, |field, cx| field.set_text(text, cx));
        }
        if !was_up || has_changed {
            self.search(cx);
        }
        cx.notify();
    }

    fn find_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<TextField> {
        if let Some(field) = self.find.field.clone() {
            return field;
        }
        let field = new_find_field(&self.find.text, window, cx);
        let focus_handle = field.focus_handle(cx);
        self.find._field_events = vec![
            cx.subscribe_in(&field, window, |pane, _, event, window, cx| match event {
                // Text set from code arrives here after its search already ran.
                TextFieldEvent::Changed(text) if *text != pane.find.text => {
                    pane.find.text.clone_from(text);
                    pane.search(cx);
                    cx.notify();
                }
                TextFieldEvent::Changed(_) => {}
                TextFieldEvent::Commit(_) => pane.step_find(CycleDirection::Next, cx),
                TextFieldEvent::Cancel => pane.close_find(window, cx),
            }),
            cx.on_focus(&focus_handle, window, |pane, window, cx| {
                pane.update_seen(window, cx);
            }),
            cx.on_blur(&focus_handle, window, |pane, window, cx| {
                pane.update_seen(window, cx);
            }),
        ];
        self.find.field = Some(field.clone());
        field
    }

    /// A new screen, or a find text set over the one before.
    pub(super) fn search(&mut self, cx: &mut Context<Self>) {
        self.find.searching = None;
        if self.find.field.is_none() {
            return;
        }
        if let Some(screen) = &mut self.screen
            && let Err(error) = screen.find(&self.find.text)
        {
            return log_error("finding in a terminal", &error);
        }
        self.search_on(cx);
    }

    /// Reads what the terminal has printed since, unless a search still
    /// under way will.
    pub(super) fn search_on(&mut self, cx: &mut Context<Self>) {
        if self.find.searching.is_some() || !self.search_slice() {
            return;
        }
        self.find.searching = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BETWEEN_SLICES).await;
                let has_more = this.update(cx, |pane, cx| {
                    let has_more = pane.search_slice();
                    if !has_more {
                        pane.find.searching = None;
                    }
                    cx.notify();
                    has_more
                });
                if !has_more.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    /// Whether more is left to read.
    fn search_slice(&mut self) -> bool {
        let Some(screen) = &mut self.screen else {
            return false;
        };
        match screen.advance_find(self.find.slice) {
            Ok(has_more) => has_more,
            Err(error) => {
                log_error("finding in a terminal", &error);
                screen.end_find();
                false
            }
        }
    }

    pub(crate) fn is_searching(&self) -> bool {
        self.find.searching.is_some()
    }

    pub(crate) fn step_find(&mut self, direction: CycleDirection, cx: &mut Context<Self>) {
        if let Some(screen) = &mut self.screen
            && let Err(error) = screen.step_find(direction)
        {
            log_error("stepping to a match in a terminal", &error);
        }
        cx.notify();
    }

    /// The user's own close, which gives the keyboard to this pane, whichever
    /// has the focus.
    pub(crate) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.field.is_some() {
            self.take_down_find(cx);
            window.focus(&self.focus_handle, cx);
        }
    }

    /// The helper's, which moves the keyboard only out of the field that goes.
    pub(crate) fn close_find_from_helper(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let had_keyboard = self.is_find_field_focused(window, cx);
        self.take_down_find(cx);
        if had_keyboard {
            window.focus(&self.focus_handle, cx);
        }
    }

    fn take_down_find(&mut self, cx: &mut Context<Self>) {
        self.find.field = None;
        self.find.searching = None;
        self.find._field_events.clear();
        if let Some(screen) = &mut self.screen {
            screen.end_find();
        }
        cx.notify();
    }

    pub(super) fn is_find_field_focused(&self, window: &Window, cx: &Context<Self>) -> bool {
        let field = self.find.field.as_ref();
        field.is_some_and(|field| field.focus_handle(cx).is_focused(window))
    }

    pub(super) fn recolor_find_field(&self, cx: &mut Context<Self>) {
        if let Some(field) = &self.find.field {
            let colors = find_field_colors(cx);
            field.update(cx, |field, cx| field.set_colors(colors, cx));
        }
    }

    /// The find text while the bar is up.
    pub(crate) fn find_bar_text(&self) -> Option<&str> {
        self.find.field.as_ref().map(|_| self.find.text.as_str())
    }

    pub(crate) fn find_bar_report(&mut self) -> Option<FindBarReport> {
        let text = self.find_bar_text()?.to_owned();
        let count = self.screen.as_mut().and_then(|screen| screen.find_count());
        Some(FindBarReport {
            text,
            total: count.map(|count| count.total),
            selected: count.and_then(|count| count.selected),
        })
    }

    /// Numbered down the scrollback, as Chrome does down a page.
    pub(super) fn find_count_label(&mut self) -> Option<String> {
        let count = self.screen.as_mut()?.find_count()?;
        let from_top = count
            .selected
            .and_then(|selected| count.total.checked_sub(selected + 1));
        Some(match_count_label(from_top, count.total))
    }

    pub(super) fn find_bar(&mut self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let field = self.find.field.clone()?;
        let count = self.find_count_label();
        Some(find_overlay(
            &cx.entity(),
            field,
            count,
            TerminalPane::step_find,
            TerminalPane::close_find,
            cx,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_selection_with_something_on_one_line_is_found_without_its_trailing_spaces() {
        assert_eq!(findable("two words  "), Some("two words"));
        assert_eq!(findable("last line\n"), Some("last line"));
        assert_eq!(findable("one\ntwo"), None);
        assert_eq!(findable("   "), None);
    }
}
