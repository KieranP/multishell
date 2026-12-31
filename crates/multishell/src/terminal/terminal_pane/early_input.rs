//! Keys and pastes made before the pane's shell is attached, in order until its screen comes.

use gpui::{App, Context};
use libghostty_vt::key::{Action, OptionAsAlt};
use multishell_terminal::input::KeyInput;

use super::TerminalPane;
use crate::hosts::Hosts;

pub(super) enum EarlyInput {
    Key {
        input: KeyInput,
        action: Action,
        option_as_alt: OptionAsAlt,
    },
    Paste(String),
}

impl TerminalPane {
    pub(super) fn awaits_shell(&self) -> bool {
        self.screen.is_none() || !self.early_input.is_empty()
    }

    /// What is typed while a host is away goes nowhere.
    fn keeps_early_input(&self, cx: &App) -> bool {
        let host = self.home.host.as_deref();
        host.is_none() || Hosts::client(host, cx).is_some_and(|it| !it.is_closed())
    }

    /// Now, or once its shell is there.
    pub(super) fn takes_a_paste(&self, cx: &App) -> bool {
        self.has_shell() || self.awaits_shell() && self.keeps_early_input(cx)
    }

    /// Whether it was kept.
    pub(super) fn keep_for_shell(&mut self, input: EarlyInput, cx: &App) -> bool {
        let is_kept = self.keeps_early_input(cx);
        if is_kept {
            self.early_input.push(input);
        }
        is_kept
    }

    /// Encoded only now, under the modes the program has set.
    pub(super) fn send_early_input(&mut self, cx: &mut Context<Self>) {
        for input in std::mem::take(&mut self.early_input) {
            match input {
                EarlyInput::Key {
                    input,
                    action,
                    option_as_alt,
                } => self.type_key(&input, action, option_as_alt, cx),
                EarlyInput::Paste(text) => {
                    self.paste(Some(text), cx);
                }
            }
        }
    }
}
