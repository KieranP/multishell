//! The pane's own find bar over its terminal, whose text outlives a close.
//! See docs/design/terminals/find.md.

use std::time::Duration;

use gpui::{Context, IntoElement, Task, Window};
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_ui::components::find_bar::MatchCount;

use super::TerminalPane;
use crate::app::log_error;
use crate::find::{FindBarReport, HasFindBar, OpenFindField, find_overlay, taken_once};

/// Around the pane and its find bar, so a find key acts on the pane that
/// holds the keyboard either way.
pub(crate) const FIND_KEY_CONTEXT: &str = "TerminalPane";
pub(crate) const FIND_FIELD_KEY_CONTEXT: &str = "TerminalPane > TextField";

/// What a search may hold the main thread for, a quarter of a 60 Hz frame.
const SEARCH_SLICE: Duration = Duration::from_millis(4);
const BETWEEN_SLICES: Duration = Duration::from_millis(4);

pub(super) struct PaneFind {
    field: Option<OpenFindField>,
    text: String,
    taken_text: Option<String>,
    /// Reads on through a scrollback too long for one slice.
    searching: Option<Task<()>>,
    pub(super) slice: Duration,
}

impl Default for PaneFind {
    fn default() -> PaneFind {
        PaneFind {
            field: None,
            text: String::new(),
            taken_text: None,
            searching: None,
            slice: SEARCH_SLICE,
        }
    }
}

/// The engine matches within a line, so only a selection on one can be found.
fn findable(selected: &str) -> Option<&str> {
    let text = selected.trim();
    (!text.is_empty() && !text.contains(['\n', '\r'])).then_some(text)
}

impl HasFindBar for TerminalPane {
    fn open_find_field(&self) -> Option<&OpenFindField> {
        self.find.field.as_ref()
    }

    fn find_field_slot(&mut self) -> &mut Option<OpenFindField> {
        &mut self.find.field
    }

    fn find_text(&self) -> &str {
        &self.find.text
    }

    fn search_typed_text(&mut self, text: &str, cx: &mut Context<Self>) {
        text.clone_into(&mut self.find.text);
        self.search(cx);
        cx.notify();
    }

    fn step_find(&mut self, direction: CycleDirection, cx: &mut Context<Self>) {
        if let Some(screen) = &mut self.screen
            && let Err(error) = screen.step_find(direction)
        {
            log_error("stepping to a match in a terminal", &error);
        }
        cx.notify();
    }

    fn forget_matches(&mut self) {
        self.find.searching = None;
        if let Some(screen) = &mut self.screen {
            screen.end_find();
        }
    }

    fn show_find_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let was_up = self.find.field.is_some();
        let has_changed = text != self.find.text;
        self.find.text = text.to_owned();
        let field = self.bring_up_find_field(window, cx);
        if field.read(cx).text() != text {
            field.update(cx, |field, cx| field.set_text(text, cx));
        }
        if !was_up || has_changed {
            self.search(cx);
        }
        cx.notify();
    }
}

impl TerminalPane {
    /// Cmd+F: the selected text the first time it is asked from outside the
    /// field, else the text found last.
    pub(crate) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let taken = if self.is_find_field_focused(window, cx) {
            None
        } else {
            let selected = self.screen.as_ref().and_then(|it| it.selected_text());
            let findable = selected.and_then(|text| findable(&text).map(str::to_owned));
            taken_once(findable, &mut self.find.taken_text)
        };
        let text = taken.unwrap_or_else(|| self.find.text.clone());
        self.find_by_hand(&text, window, cx);
    }

    /// Ghostty's `search_selection`; whether something selected can be found.
    pub(super) fn find_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let selected = self.screen.as_ref().and_then(|it| it.selected_text());
        let Some(text) = selected.as_deref().and_then(findable) else {
            return false;
        };
        self.find_by_hand(text, window, cx);
        true
    }

    /// The keyboard goes to the bar with the text.
    fn find_by_hand(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.show_find_text(text, window, cx);
        let field = self.bring_up_find_field(window, cx);
        field.update(cx, |field, cx| field.take_keyboard(window, cx));
    }

    /// A new screen, or a find text set over the one before.
    pub(super) fn search(&mut self, cx: &mut Context<Self>) {
        self.find.searching = None;
        if self.find.field.is_none() {
            return;
        }
        if let Some(screen) = &mut self.screen
            && let Err(error) = screen.set_find_text(&self.find.text)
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
    pub(super) fn find_count(&mut self) -> Option<MatchCount> {
        let count = self.screen.as_mut()?.find_count()?;
        Some(MatchCount {
            selected: count
                .selected
                .and_then(|selected| count.total.checked_sub(selected + 1)),
            total: count.total,
        })
    }

    pub(super) fn find_bar(&mut self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let field = self.find_field()?.clone();
        let count = self.find_count();
        Some(find_overlay(&cx.entity(), field, count, cx))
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
