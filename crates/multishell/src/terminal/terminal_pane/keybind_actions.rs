//! What a pane's keybinds do, and when the program gets their keys as well.
//! See docs/design/terminals/keybinds.md.

use gpui::{Context, Window};
use libghostty_vt::key::Action;
use libghostty_vt::terminal::ScrollViewport;
use multishell_platform::{open_in_default_application, selection_clipboard};
use multishell_terminal::active_keybinds::KeyMeaning;
use multishell_terminal::config::{FileUse, KeybindAction, WrittenFile};
use multishell_terminal::input::KeyInput;
use multishell_terminal::screen::ClipboardKind;
use multishell_terminal::terminal_font::{font_size_within_limits, stepped_font_size};
use multishell_ui::clipboard::copy_text;

use super::keyboard::InputSource;
use super::{TerminalPane, TerminalPaneEvent, log_failure};
use crate::app::log_error;
use crate::find::HasFindBar;
use crate::terminal::written_text;
use crate::window_keybinds;

impl TerminalPane {
    /// Whether a keybind took the key, leaving nothing to type.
    pub(super) fn run_bound_key(
        &mut self,
        input: &KeyInput,
        source: InputSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let keybinds = &self.settings.keybinds;
        let keybind = match self.keyboard.keybinds.read_key(keybinds, input) {
            KeyMeaning::Unbound => return false,
            KeyMeaning::Ignored => return true,
            KeyMeaning::BreaksSequence => {
                self.send_held_back_keys();
                return false;
            }
            KeyMeaning::Leads => {
                let typed = self.encoded(input, Action::Press, self.option_as_alt(source, cx));
                self.keyboard.keybinds.hold_back(typed);
                return true;
            }
            KeyMeaning::Bound(keybind) => keybind,
        };
        let mut performed = false;
        for action in &keybind.actions {
            performed |= self.run_keybind(action.clone(), source, window, cx);
        }
        if keybind.is_for_every_pane {
            cx.emit(TerminalPaneEvent::KeybindForOtherPanes {
                actions: keybind.actions.clone(),
                source,
            });
        }
        let goes_through = keybind.lets_key_through(performed);
        if goes_through {
            self.send_held_back_keys();
        } else {
            self.keyboard.keybinds.end_sequence();
        }
        !goes_through
    }

    /// Another pane's `all:` keybind, less what only one pane can do.
    pub(crate) fn run_other_panes_keybind(
        &mut self,
        actions: &[KeybindAction],
        source: InputSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for action in actions.iter().filter(|action| !action.acts_once()) {
            self.run_keybind(action.clone(), source, window, cx);
        }
    }

    fn send_held_back_keys(&mut self) {
        let typed = self.keyboard.keybinds.end_sequence();
        self.send(typed);
    }

    /// Whether the action could act, which decides where a `performable:`
    /// binding's key goes.
    pub(super) fn run_keybind(
        &mut self,
        action: KeybindAction,
        source: InputSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use KeybindAction::*;
        let performed = match action {
            CopyToClipboard => self.copy_selection(cx),
            CopyEscapesToClipboard => {
                let text = self
                    .screen
                    .as_ref()
                    .and_then(|screen| screen.selected_text_with_escapes());
                copy(text, cx)
            }
            CopyLink => {
                let pointer = window.mouse_position();
                let link = self.link_under(pointer, window.modifiers(), cx);
                copy(link.map(|link| link.target.text().to_owned()), cx)
            }
            CopyTitle => copy(self.summary.title.clone(), cx),
            PasteFromClipboard => self.paste_from_clipboard(source, cx),
            PasteFromSelection => {
                self.paste_copied(selection_clipboard::read(cx), ClipboardKind::Selection, cx)
            }
            SelectAll => self.select_all(cx),
            ClearScreen => self.clear_screen(cx),
            Reset => {
                if let Some(opened) = self.connection.opened() {
                    let reset = opened.client.reset_screen(opened.session);
                    log_failure("resetting a terminal", reset, cx);
                }
                true
            }
            IncreaseFontSize(step) => {
                self.font_size_by_key = Some(stepped_font_size(self.font_size(), step, true));
                true
            }
            DecreaseFontSize(step) => {
                self.font_size_by_key = Some(stepped_font_size(self.font_size(), step, false));
                true
            }
            SetFontSize(points) => {
                self.font_size_by_key = Some(font_size_within_limits(points));
                true
            }
            ResetFontSize => {
                self.font_size_by_key = None;
                true
            }
            ToggleMouseReporting => {
                self.toggle_mouse_reporting();
                true
            }
            ToggleSecureEntry => {
                self.keyboard.wants_secure_entry = !self.keyboard.wants_secure_entry;
                self.follow_secure_entry(cx);
                true
            }
            WriteBytes(bytes) => self.send_from_keybind(bytes),
            WriteCursorKey {
                normal,
                application,
            } => {
                let screen = self.screen.as_ref();
                let sends_application =
                    screen.is_some_and(|screen| screen.has_application_cursor_keys());
                self.send_from_keybind(match sends_application {
                    true => application,
                    false => normal,
                })
            }
            WriteFile(file) => {
                self.write_file(file, source, cx);
                true
            }
            OpenFind => {
                self.open_find(window, cx);
                true
            }
            FindSelection => self.find_selection(window, cx),
            FindText(text) if text.is_empty() => self.close_find_bar(window, cx),
            FindText(text) => {
                self.show_find_text(&text, window, cx);
                true
            }
            StepFind(direction) => {
                let is_finding = self.find_bar_text().is_some();
                if is_finding {
                    self.step_find(direction, cx);
                }
                is_finding
            }
            CloseFind => self.close_find_bar(window, cx),
            EndKeySequence => {
                self.send_held_back_keys();
                true
            }
            ActivateKeyTable { name, is_one_shot } => {
                let keybinds = &self.settings.keybinds;
                let active = &mut self.keyboard.keybinds;
                active.activate_table(keybinds, name, is_one_shot)
            }
            DeactivateKeyTable => self.keyboard.keybinds.deactivate_table(),
            DeactivateAllKeyTables => self.keyboard.keybinds.deactivate_all_tables(),
            Ignore => true,
            InWindow(action) => window_keybinds::run(action, self.id, cx),
            NotInThisApp => false,
            action => self.run_screen_keybind(action),
        };
        cx.notify();
        performed
    }

    fn run_screen_keybind(&mut self, action: KeybindAction) -> bool {
        use KeybindAction::*;
        let Some(screen) = &mut self.screen else {
            return false;
        };
        let rows = screen.size().rows;
        match action {
            AdjustSelection(adjustment) => return screen.adjust_selection(adjustment),
            ScrollToTop => screen.scroll(ScrollViewport::Top),
            ScrollToBottom => screen.scroll(ScrollViewport::Bottom),
            ScrollToSelection => return screen.scroll_to_selection(),
            ScrollToRow(row) => screen.scroll(ScrollViewport::Row(row)),
            ScrollPageUp => screen.scroll(ScrollViewport::Delta(-(rows as isize))),
            ScrollPageDown => screen.scroll(ScrollViewport::Delta(rows as isize)),
            ScrollPageFractional(fraction) => {
                screen.scroll(ScrollViewport::Delta(page_fraction_rows(rows, fraction)));
            }
            ScrollPageLines(lines) => screen.scroll(ScrollViewport::Delta(lines as isize)),
            JumpToPrompt(prompts) => screen.scroll(ScrollViewport::DeltaPrompt(prompts)),
            _ => return false,
        }
        true
    }

    pub(super) fn copy_selection(&mut self, cx: &mut Context<Self>) -> bool {
        let text = self
            .screen
            .as_ref()
            .and_then(|screen| screen.text_to_copy());
        let is_copied = copy(text, cx);
        if is_copied
            && self.settings.selection_clear_on_copy
            && let Some(screen) = &mut self.screen
        {
            screen.clear_selection();
            cx.notify();
        }
        is_copied
    }

    pub(super) fn paste_from_clipboard(
        &mut self,
        source: InputSource,
        cx: &mut Context<Self>,
    ) -> bool {
        let text = self.clipboard_text(source, cx);
        self.paste_copied(text, ClipboardKind::Clipboard, cx)
    }

    pub(super) fn toggle_mouse_reporting(&mut self) {
        self.mouse_reporting_toggle = Some(!self.reports_mouse());
    }

    /// As typing does, it shows what it was sent to.
    fn send_from_keybind(&mut self, bytes: Vec<u8>) -> bool {
        self.send(bytes);
        if let Some(screen) = &mut self.screen {
            screen.scroll(ScrollViewport::Bottom);
        }
        true
    }

    /// Done by the session, whose terminal is the truth; the cleared screen
    /// comes back as output. Ghostty leaves the other screen alone.
    fn clear_screen(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(screen) = &mut self.screen else {
            return false;
        };
        if screen.is_alternate_screen() {
            return false;
        }
        screen.clear_selection();
        if let Some(opened) = self.connection.opened() {
            let cleared = opened.client.clear_screen(opened.session);
            log_failure("clearing a terminal's screen", cleared, cx);
        }
        true
    }

    fn close_find_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let is_finding = self.find_bar_text().is_some();
        self.close_find_where_it_is(window, cx);
        is_finding
    }

    /// On this machine, as a dropped file is, whatever host the pane is on.
    fn write_file(&mut self, file: WrittenFile, source: InputSource, cx: &mut Context<Self>) {
        let Some(screen) = &self.screen else {
            return;
        };
        let text = match screen.written(file.part, file.format) {
            Ok(Some(text)) => text,
            Ok(None) => return,
            Err(error) => return log_error("reading a terminal's text", &error),
        };
        let Some(path) = written_text::save(&text, file, cx) else {
            return;
        };
        match file.then {
            FileUse::CopyPath => {
                copy(Some(path.to_string_lossy().into_owned()), cx);
            }
            FileUse::PastePath => {
                let words = self.copied_files_text(&[path], source, cx);
                self.paste(words, cx);
            }
            FileUse::Open => open_in_default_application(&path, cx),
        }
    }
}

/// Whether there was any text to copy.
fn copy(text: Option<String>, cx: &mut Context<TerminalPane>) -> bool {
    let Some(text) = text.filter(|text| !text.is_empty()) else {
        return false;
    };
    copy_text(text, cx);
    true
}

/// Ghostty's `scroll_page_fractional`, rounded toward zero.
fn page_fraction_rows(rows: u16, fraction: f32) -> isize {
    (f32::from(rows) * fraction).trunc() as isize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fractional_page_scroll_drops_the_part_row_as_ghostty_does() {
        assert_eq!(page_fraction_rows(5, 0.5), 2);
        assert_eq!(page_fraction_rows(5, -0.5), -2);
        assert_eq!(page_fraction_rows(24, 1.0), 24);
    }
}
