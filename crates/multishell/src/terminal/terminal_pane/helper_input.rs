//! What the helper types, pastes and presses in a pane from outside it, and
//! reads from it. Each is `false` or `None` before the pane has a screen.

use gpui::{Context, Window};
use libghostty_vt::key::{Action, OptionAsAlt};
use multishell_daemon::control::ControlKey;
use multishell_platform::KeySide;
use multishell_terminal::input::{HeldKeys, KeyInput, committed_key};

use super::TerminalPane;
use super::keyboard::InputSource;
use super::named_key::named_key;
use crate::app::log_error;

/// Alt is Alt here whatever `macos-option-as-alt` says: the accents Option
/// types belong to a layout, and the helper names keys of none.
pub(super) const HELPER_OPTION_AS_ALT: OptionAsAlt = OptionAsAlt::True;

impl TerminalPane {
    /// Typed as an input method commits text, then the Return key, as a
    /// person typing would: a paste's newline is held at a bracketing prompt.
    pub(crate) fn type_from_helper(
        &mut self,
        text: &str,
        pressing_return: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.screen.is_none() {
            return false;
        }
        if !text.is_empty() {
            let text = committed_key(None, text);
            self.type_key(&text, Action::Press, HELPER_OPTION_AS_ALT, cx);
        }
        if pressing_return {
            let enter = ControlKey {
                key: "enter".to_owned(),
                modifiers: Vec::new(),
            };
            self.press_and_let_go(&named_key(&enter), false, window, cx);
        }
        true
    }

    /// Never asked about: no request waits on a dialog.
    pub(crate) fn paste_from_helper(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        self.paste_unasked(text, cx)
    }

    /// Edit > Paste, which the helper chose.
    pub(crate) fn paste_clipboard_from_helper(&mut self, cx: &mut Context<Self>) {
        self.paste_from_clipboard(InputSource::Helper, cx);
    }

    /// Each key in turn, a keybind taking its own as under a person's hands.
    pub(crate) fn press_from_helper(
        &mut self,
        keys: &[ControlKey],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.screen.is_none() {
            return false;
        }
        for key in keys {
            self.press_and_let_go(&named_key(key), true, window, cx);
        }
        true
    }

    /// Its modifiers go down before it and up after, as on a keyboard.
    fn press_and_let_go(
        &mut self,
        input: &KeyInput,
        runs_keybinds: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut held = HeldKeys::default();
        let down = held.change_modifiers(input.modifiers, false, KeySide::Left);
        self.send_key_changes(&down, HELPER_OPTION_AS_ALT);
        if !runs_keybinds || !self.run_bound_key(input, InputSource::Helper, window, cx) {
            held.press(input);
            self.type_key(input, Action::Press, HELPER_OPTION_AS_ALT, cx);
        }
        self.send_key_changes(&held.release_all(), HELPER_OPTION_AS_ALT);
    }

    pub(crate) fn text(&self, including_scrollback: bool) -> Option<String> {
        let text = self.screen.as_ref()?.text(including_scrollback);
        text.inspect_err(|error| log_error("reading a terminal's text", error))
            .ok()
    }
}
