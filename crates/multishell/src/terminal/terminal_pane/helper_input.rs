//! What the helper types, pastes and presses in a pane from outside it, and
//! reads from it. Each is `false` or `None` before the pane has a screen.

use gpui::Context;
use libghostty_vt::key::OptionAsAlt;
use multishell_daemon::control::ControlKey;

use super::TerminalPane;
use super::keyboard::InputSource;
use crate::app::log_error;
use crate::terminal::input::{KeyInput, committed_key, named_key};

impl TerminalPane {
    /// Typed as an input method commits text, then the Return key, as a
    /// person typing would: a paste's newline is held at a bracketing prompt.
    pub(crate) fn type_from_helper(
        &mut self,
        text: &str,
        pressing_return: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.screen.is_none() {
            return false;
        }
        if !text.is_empty() {
            self.type_as_us_keyboard(&committed_key(None, text), cx);
        }
        if pressing_return {
            let enter = ControlKey {
                key: "enter".to_owned(),
                modifiers: Vec::new(),
            };
            self.type_as_us_keyboard(&named_key(&enter), cx);
        }
        true
    }

    /// Never asked about: no request waits on a dialog.
    pub(crate) fn paste_from_helper(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        if self.screen.is_none() {
            return false;
        }
        self.paste_unasked(text, cx);
        true
    }

    /// Each key in turn, a keybind taking its own as under a person's hands.
    pub(crate) fn press_from_helper(
        &mut self,
        keys: &[ControlKey],
        cx: &mut Context<Self>,
    ) -> bool {
        if self.screen.is_none() {
            return false;
        }
        for key in keys {
            let input = named_key(key);
            if !self.run_bound_key(&input, InputSource::Helper, cx) {
                self.type_as_us_keyboard(&input, cx);
            }
        }
        true
    }

    /// Alt is Alt here whatever `macos-option-as-alt` says: the accents Option
    /// types belong to a layout, and the helper names keys of none.
    fn type_as_us_keyboard(&mut self, input: &KeyInput, cx: &mut Context<Self>) {
        self.type_key(input, OptionAsAlt::True, cx);
    }

    pub(crate) fn text(&self, including_scrollback: bool) -> Option<String> {
        let text = self.screen.as_ref()?.text(including_scrollback);
        text.inspect_err(|error| log_error("reading a terminal's text", error))
            .ok()
    }
}
