//! Keys reaching a pane: Ghostty's keybinds, then the encoder, with text
//! through the platform's input handler so accents and input methods compose.

use std::ops::Range;

use gpui::{
    Bounds, ClipboardItem, Context, EntityInputHandler, KeyDownEvent, KeyUpEvent, Pixels,
    UTF16Selection, Window, point, px, size,
};
use libghostty_vt::key::OptionAsAlt;
use libghostty_vt::terminal::ScrollViewport;

use super::{TerminalPane, TerminalPaneEvent, log_failure};
use crate::app::log_error;
use crate::platform::selection_clipboard;
use crate::terminal::config::KeybindAction;
use crate::terminal::input::{
    KeyInput, committed_key, is_alt_meta, is_left_to_input_handler, key_input,
};
use crate::terminal::screen::PasteOrigin;
use crate::terminal::terminal_font::stepped_font_size;

/// Whose key or click it is: only the user's own paste is worded for an
/// agent's prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InputSource {
    User,
    Helper,
}

#[derive(Debug, Default)]
pub(super) struct KeyboardState {
    /// The key let through to the input handler, whose text comes back
    /// through it within the same key press.
    let_through: Option<KeyInput>,
    /// What an input method is composing, drawn at the cursor until it
    /// commits.
    pub(super) preedit: Option<String>,
}

impl TerminalPane {
    pub(super) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(input) = key_input(&event.keystroke) else {
            return;
        };
        if self.run_bound_key(&input, InputSource::User, cx) {
            cx.stop_propagation();
            return;
        }
        let is_alt_meta = is_alt_meta(self.settings.option_as_alt);
        if is_left_to_input_handler(&input, is_alt_meta, event.is_held) {
            self.keyboard.let_through = Some(input);
            return;
        }
        cx.stop_propagation();
        self.type_key(&input, self.settings.option_as_alt, cx);
    }

    /// Whether a keybind took the key, leaving nothing to type.
    pub(super) fn run_bound_key(
        &mut self,
        input: &KeyInput,
        source: InputSource,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(binding) = self.settings.keybinds.binding_for_key(input).cloned() else {
            return false;
        };
        let performed = self.run_keybind(binding.action.clone(), source, cx);
        !binding.lets_key_through(performed)
    }

    /// A key whose text never came back leaves nothing for a later commit
    /// to be taken for.
    pub(super) fn key_up(&mut self, _: &KeyUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.keyboard.let_through = None;
    }

    pub(super) fn type_key(
        &mut self,
        input: &KeyInput,
        option_as_alt: OptionAsAlt,
        cx: &mut Context<Self>,
    ) {
        let Some(screen) = &mut self.screen else {
            return;
        };
        let bytes = match screen.encode_key(input, option_as_alt) {
            Ok(bytes) => bytes,
            Err(error) => return log_error("encoding a key", &error),
        };
        if bytes.is_empty() {
            return;
        }
        if self.settings.selection_clear_on_typing {
            screen.clear_selection();
        }
        if self.settings.scroll_to_bottom.on_keystroke {
            screen.scroll(ScrollViewport::Bottom);
        }
        self.send(bytes);
        cx.notify();
    }

    fn commit_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let let_through = self.keyboard.let_through.take();
        if text.is_empty() {
            return;
        }
        let key = committed_key(let_through, text);
        self.type_key(&key, self.settings.option_as_alt, cx);
    }

    /// Whether the action could act, which decides where a `performable:`
    /// binding's key goes.
    pub(super) fn run_keybind(
        &mut self,
        action: KeybindAction,
        source: InputSource,
        cx: &mut Context<Self>,
    ) -> bool {
        let performed = match action {
            KeybindAction::PasteFromClipboard => {
                let text = self.clipboard_text(source, cx);
                self.paste_copied(text, PasteOrigin::Clipboard, cx)
            }
            KeybindAction::PasteFromSelection => {
                self.paste_copied(selection_clipboard::read(cx), PasteOrigin::Selection, cx)
            }
            KeybindAction::ClearScreen => self.clear_screen(cx),
            KeybindAction::Reset => {
                if let (Some(client), Some(session)) = (&self.client, self.session) {
                    log_failure("resetting a terminal", client.reset_screen(session), cx);
                }
                true
            }
            KeybindAction::IncreaseFontSize(step) => {
                self.font_size_by_key = Some(stepped_font_size(self.font_size(), step, true));
                true
            }
            KeybindAction::DecreaseFontSize(step) => {
                self.font_size_by_key = Some(stepped_font_size(self.font_size(), step, false));
                true
            }
            KeybindAction::ResetFontSize => {
                self.font_size_by_key = None;
                true
            }
            KeybindAction::ToggleMouseReporting => {
                self.mouse_reporting_toggle = Some(!self.reports_mouse());
                true
            }
            KeybindAction::WriteBytes(bytes) => {
                self.send(bytes);
                true
            }
            KeybindAction::Ignore => true,
            action => self.run_screen_keybind(action, cx),
        };
        cx.notify();
        performed
    }

    fn run_screen_keybind(&mut self, action: KeybindAction, cx: &mut Context<Self>) -> bool {
        let Some(screen) = &mut self.screen else {
            return false;
        };
        let rows = screen.size().rows;
        match action {
            KeybindAction::CopyToClipboard => {
                let Some(text) = screen.selected_text() else {
                    return false;
                };
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            KeybindAction::SelectAll => screen.select_all(),
            KeybindAction::ScrollToTop => screen.scroll(ScrollViewport::Top),
            KeybindAction::ScrollToBottom => screen.scroll(ScrollViewport::Bottom),
            KeybindAction::ScrollPageUp => screen.scroll(ScrollViewport::Delta(-(rows as isize))),
            KeybindAction::ScrollPageDown => screen.scroll(ScrollViewport::Delta(rows as isize)),
            KeybindAction::ScrollPageFractional(fraction) => {
                screen.scroll(ScrollViewport::Delta(page_fraction_rows(rows, fraction)));
            }
            KeybindAction::ScrollPageLines(lines) => {
                screen.scroll(ScrollViewport::Delta(lines as isize));
            }
            KeybindAction::JumpToPrompt(prompts) => {
                screen.scroll(ScrollViewport::DeltaPrompt(prompts));
            }
            _ => return false,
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
        if let (Some(client), Some(session)) = (&self.client, self.session) {
            log_failure(
                "clearing a terminal's screen",
                client.clear_screen(session),
                cx,
            );
        }
        true
    }

    pub(super) fn paste(&mut self, text: Option<String>, cx: &mut Context<Self>) -> bool {
        let (Some(text), Some(screen)) = (text, &self.screen) else {
            return false;
        };
        if screen.is_safe_to_paste(&text) {
            self.paste_unasked(&text, cx);
        } else {
            cx.emit(TerminalPaneEvent::UnsafePaste(text));
        }
        true
    }

    /// `false` where no session took it: none has started, or its host is away.
    pub(crate) fn paste_unasked(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let Some(screen) = &mut self.screen else {
            return false;
        };
        let bytes = screen.encode_paste(text);
        screen.scroll(ScrollViewport::Bottom);
        let is_taken = self.send(bytes);
        cx.notify();
        is_taken
    }

    /// The cursor's cell in the window, where an input method puts its
    /// candidates.
    fn cursor_bounds(&mut self) -> Option<Bounds<Pixels>> {
        let layout = self.layout?;
        let cursor = self.screen.as_mut()?.frame().cursor?;
        let origin = layout.bounds.origin
            + point(
                px(layout.insets.left + f32::from(cursor.column) * layout.cell.width),
                px(layout.insets.top + f32::from(cursor.row) * layout.cell.height),
            );
        Some(Bounds::new(
            origin,
            size(px(layout.cell.width), px(layout.cell.height)),
        ))
    }
}

/// Ghostty's `scroll_page_fractional`, rounded toward zero.
fn page_fraction_rows(rows: u16, fraction: f32) -> isize {
    (f32::from(rows) * fraction).trunc() as isize
}

fn utf16_length(text: &str) -> usize {
    text.encode_utf16().count()
}

impl EntityInputHandler for TerminalPane {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let units: Vec<u16> = self.keyboard.preedit.as_ref()?.encode_utf16().collect();
        let range = range.start.min(units.len())..range.end.min(units.len());
        *adjusted_range = Some(range.clone());
        Some(String::from_utf16_lossy(&units[range]))
    }

    /// The caret sits at the end of what is being composed, as a terminal
    /// has no selection an input method could edit.
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = self.keyboard.preedit.as_deref().map_or(0, utf16_length);
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let preedit = self.keyboard.preedit.as_deref()?;
        Some(0..utf16_length(preedit))
    }

    /// Ghostty's macOS app drops what was being composed, sending nothing.
    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.keyboard.preedit = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.keyboard.preedit = None;
        self.commit_text(text, cx);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        new_text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.keyboard.let_through = None;
        self.keyboard.preedit = (!new_text.is_empty()).then(|| new_text.to_owned());
        if self.settings.selection_clear_on_typing
            && let Some(screen) = &mut self.screen
        {
            screen.clear_selection();
        }
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        self.cursor_bounds()
    }

    fn character_index_for_point(
        &mut self,
        _: gpui::Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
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
