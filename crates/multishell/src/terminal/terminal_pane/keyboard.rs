//! Keys reaching a pane: its keybinds, then the encoder, with text through
//! the platform's input handler so accents and input methods compose.

use std::ops::Range;

use gpui::{
    App, Bounds, Context, EntityInputHandler, KeyDownEvent, KeyUpEvent, Keystroke,
    ModifiersChangedEvent, Pixels, UTF16Selection, Window, point, px, size,
};
use libghostty_vt::focus;
use libghostty_vt::key::{Action, Key, OptionAsAlt};
use libghostty_vt::terminal::ScrollViewport;
use multishell_core::shared::text::utf16_length;
use multishell_platform::{KeyMotion, moved_modifier_side, native_key};
use multishell_terminal::active_keybinds::ActiveKeybinds;
use multishell_terminal::composed_text::candidate_place;
use multishell_terminal::input::{
    HeldKeys, KeyChange, KeyInput, committed_key, is_left_to_input_handler, is_left_to_macos,
    key_input, option_as_alt_on_layout, types_text,
};

use super::connection::Connection;
use super::helper_input::HELPER_OPTION_AS_ALT;
use super::{TerminalPane, TerminalPaneEvent};
use crate::app::log_error;
use crate::terminal::secure_entry;

/// Whose key or click it is: only the user's own paste is worded for an
/// agent's prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InputSource {
    User,
    Helper,
}

#[derive(Debug, Default)]
pub(super) struct KeyboardState {
    /// The key let through to the input handler, whose text comes back
    /// through it within the same key press.
    let_through: Option<KeyInput>,
    held: HeldKeys,
    /// The pane has the keyboard of a window in front, as the program was
    /// told if it asked.
    has_keyboard: bool,
    /// At a password prompt, or turned by the `toggle_secure_input` key.
    pub(super) wants_secure_entry: bool,
    pub(super) keybinds: ActiveKeybinds,
    /// What an input method is composing, drawn at the cursor until it
    /// commits.
    pub(super) preedit: Option<String>,
    /// The Left being pressed made an input method commit, and GPUI hands it on after the text.
    left_has_committed: bool,
}

/// The Korean input methods leave the caret where it is on a Left that commits.
fn is_plain_left_being_pressed() -> bool {
    const LEFT_ARROW_KEY_CODE: u16 = 123;
    native_key(KeyMotion::Down).is_some_and(|key| {
        let held = key.modifiers;
        key.code == LEFT_ARROW_KEY_CODE
            && !(held.shift || held.control || held.alt || held.platform)
    })
}

impl KeyboardState {
    pub(super) fn has_keyboard(&self) -> bool {
        self.has_keyboard
    }
}

impl TerminalPane {
    pub(super) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if std::mem::take(&mut self.keyboard.left_has_committed) {
            cx.stop_propagation();
            return;
        }
        let Some(pressed) = self.read_keystroke(&event.keystroke, KeyMotion::Down, cx) else {
            return;
        };
        let input = self.remapped(&pressed);
        if self.run_bound_key(&input, InputSource::User, window, cx) {
            cx.stop_propagation();
            return;
        }
        if is_left_to_macos(&pressed) {
            return;
        }
        let option_as_alt = self.option_as_alt(InputSource::User, cx);
        let is_alt_meta = input.is_alt_meta(option_as_alt);
        // The handler goes by the keys held, and types nothing under Control.
        if types_text(pressed.modifiers)
            && is_left_to_input_handler(&input, is_alt_meta, event.is_held)
        {
            self.keyboard.let_through = Some(pressed);
            return;
        }
        cx.stop_propagation();
        let action = match event.is_held {
            true => Action::Repeat,
            false => Action::Press,
        };
        self.keyboard.held.press(&pressed);
        self.type_key(&input, action, option_as_alt, cx);
    }

    fn read_keystroke(
        &self,
        keystroke: &Keystroke,
        motion: KeyMotion,
        cx: &App,
    ) -> Option<KeyInput> {
        let input = KeyInput {
            is_caps_locked: self.keyboard.held.is_caps_locked(),
            is_right_option: self.keyboard.held.is_right_option_held(),
            ..key_input(keystroke)?
        };
        Some(match native_key(motion) {
            Some(native) => input.with_native(native, self.option_as_alt(InputSource::User, cx)),
            None => input,
        })
    }

    /// By `key-remap`. The keys held keep the modifiers that were pressed, which say how
    /// each is let go.
    fn remapped(&self, pressed: &KeyInput) -> KeyInput {
        let held = &self.keyboard.held;
        let remaps = &self.settings.key_remaps;
        let modifiers = remaps.remapped(pressed.modifiers, |key| held.is_held(key));
        KeyInput {
            modifiers,
            is_alt_remapped: modifiers.alt && !pressed.modifiers.alt,
            ..pressed.clone()
        }
    }

    /// A key a sequence begun or a key table active names, which comes here
    /// before the app's own shortcuts; whether it was one.
    pub(super) fn take_key_before_app(
        &mut self,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(pressed) = self.read_keystroke(keystroke, KeyMotion::Down, cx) else {
            return false;
        };
        let keybinds = &self.settings.keybinds;
        let input = self.remapped(&pressed);
        if !self.keyboard.keybinds.takes_before_app(keybinds, &input) {
            return false;
        }
        if !self.run_bound_key(&input, InputSource::User, window, cx) {
            self.keyboard.held.press(&pressed);
            let option_as_alt = self.option_as_alt(InputSource::User, cx);
            self.type_key(&input, Action::Press, option_as_alt, cx);
        }
        true
    }

    /// A key whose text never came back leaves nothing for a later commit
    /// to be taken for.
    pub(super) fn key_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.keyboard.let_through = None;
        self.keyboard.left_has_committed = false;
        let let_go = self.read_keystroke(&event.keystroke, KeyMotion::Up, cx);
        if let Some(released) = let_go.and_then(|key| self.keyboard.held.release(&key)) {
            self.send_key_changes(&[released], self.option_as_alt(InputSource::User, cx));
        }
    }

    /// An input method owns the modifiers while it composes.
    pub(super) fn modifiers_changed(
        &mut self,
        event: &ModifiersChangedEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut changes = self.keyboard.held.change_modifiers(
            event.modifiers,
            event.capslock.on,
            moved_modifier_side(),
        );
        if self.keyboard.preedit.is_some() {
            changes.retain(|change| change.action == Action::Release);
        }
        self.send_key_changes(&changes, self.option_as_alt(InputSource::User, cx));
    }

    /// The program is told first of the keys still down, whose releases go
    /// to whatever has the keyboard next.
    pub(super) fn keyboard_came_or_went(
        &mut self,
        has_keyboard: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if has_keyboard == self.keyboard.has_keyboard {
            return;
        }
        self.keyboard.has_keyboard = has_keyboard;
        self.follow_pointer_hiding(cx);
        self.follow_secure_entry(cx);
        if has_keyboard {
            let held = &mut self.keyboard.held;
            held.begin(window.modifiers(), window.capslock().on);
        } else {
            let changes = self.keyboard.held.release_all();
            self.send_key_changes(&changes, self.option_as_alt(InputSource::User, cx));
        }
        self.report_focus();
    }

    pub(super) fn set_at_password_prompt(&mut self, is_up: bool, cx: &mut Context<Self>) {
        if let Some(screen) = &mut self.screen
            && screen.set_at_password_prompt(is_up)
        {
            cx.notify();
        }
        self.keyboard.wants_secure_entry = is_up;
        self.follow_secure_entry(cx);
    }

    /// Only with the keyboard, which no window behind another app has: kept on
    /// then, it would hide that app's keys from every other one.
    pub(super) fn follow_secure_entry(&self, cx: &mut Context<Self>) {
        let is_wanted = self.keyboard.has_keyboard
            && self.keyboard.wants_secure_entry
            && self.settings.auto_secure_input;
        secure_entry::follow(cx.entity_id(), is_wanted, cx);
    }

    /// Sent too as a program first asks, which tells it how things stand.
    pub(super) fn report_focus(&self) {
        if !self
            .screen
            .as_ref()
            .is_some_and(|screen| screen.reports_focus())
        {
            return;
        }
        let event = match self.keyboard.has_keyboard {
            true => focus::Event::Gained,
            false => focus::Event::Lost,
        };
        let mut report = [0; 8];
        match event.encode(&mut report) {
            Ok(length) => {
                self.send(report[..length].to_vec());
            }
            Err(error) => log_error("encoding a focus report", &error),
        }
    }

    /// Nothing but what the program asked to hear, so the selection and the
    /// place in the scrollback stay.
    pub(super) fn send_key_changes(&mut self, changes: &[KeyChange], option_as_alt: OptionAsAlt) {
        let remapped: Vec<KeyInput> = changes.iter().map(|it| self.remapped(&it.input)).collect();
        let Some(screen) = &mut self.screen else {
            return;
        };
        let mut sent = Vec::new();
        for (change, input) in changes.iter().zip(&remapped) {
            match screen.encode_key(input, change.action, option_as_alt) {
                Ok(bytes) => sent.extend(bytes),
                Err(error) => log_error("encoding a key let go", &error),
            }
        }
        self.send(sent);
    }

    /// What a key sends the program, under the modes it has set.
    pub(super) fn encoded(
        &mut self,
        input: &KeyInput,
        action: Action,
        option_as_alt: OptionAsAlt,
    ) -> Vec<u8> {
        let Some(screen) = &mut self.screen else {
            return Vec::new();
        };
        let encoded = screen.encode_key(input, action, option_as_alt);
        encoded.unwrap_or_else(|error| {
            log_error("encoding a key", &error);
            Vec::new()
        })
    }

    pub(super) fn option_as_alt(&self, source: InputSource, cx: &App) -> OptionAsAlt {
        match source {
            InputSource::User => self
                .settings
                .option_as_alt
                .unwrap_or_else(|| option_as_alt_on_layout(cx.keyboard_layout().id())),
            InputSource::Helper => HELPER_OPTION_AS_ALT,
        }
    }

    pub(super) fn type_key(
        &mut self,
        input: &KeyInput,
        action: Action,
        option_as_alt: OptionAsAlt,
        cx: &mut Context<Self>,
    ) {
        let bytes = self.encoded(input, action, option_as_alt);
        let Some(screen) = self.screen.as_mut().filter(|_| !bytes.is_empty()) else {
            return;
        };
        if matches!(self.connection, Connection::FailedAtStart) {
            return cx.emit(TerminalPaneEvent::Exited);
        }
        if self.settings.selection_clear_on_typing || input.key == Key::Escape {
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
        let has_key = let_through.is_some();
        let key = committed_key(let_through, text);
        if has_key {
            self.keyboard.held.press(&key);
        }
        let key = self.remapped(&key);
        let option_as_alt = self.option_as_alt(InputSource::User, cx);
        self.type_key(&key, Action::Press, option_as_alt, cx);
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

    /// Where in the window an input method puts its candidates.
    fn candidate_bounds(&self, range: Range<usize>) -> Option<Bounds<Pixels>> {
        let layout = self.layout?;
        let screen = self.screen.as_ref()?;
        let cursor = screen.cursor_wherever_scrolled()?;
        let composed = self.keyboard.preedit.as_deref().unwrap_or_default();
        let room = screen.size().columns.saturating_sub(cursor.column + 1);
        let place = candidate_place(composed, range, room);
        let cell = layout.cell;
        let origin = layout.bounds.origin
            + point(
                px(layout.insets.left + (f32::from(cursor.column) + place.offset) * cell.width),
                px(layout.insets.top + f32::from(cursor.row) * cell.height),
            );
        Some(Bounds::new(
            origin,
            size(px(place.width * cell.width), px(cell.height)),
        ))
    }
}

fn is_lone_control(text: &str) -> bool {
    matches!(text.as_bytes(), [byte] if *byte < b' ')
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
        let was_composing = self.keyboard.preedit.take().is_some();
        self.keyboard.left_has_committed = was_composing && is_plain_left_being_pressed();
        // The input method's own key, a Tab or an Escape that ends what it composed.
        if was_composing && is_lone_control(text) {
            self.keyboard.let_through = None;
        } else {
            self.commit_text(text, cx);
        }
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
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        self.candidate_bounds(range)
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
