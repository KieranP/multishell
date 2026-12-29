//! Keys reaching a pane: its keybinds, then the encoder, with text through
//! the platform's input handler so accents and input methods compose.

use std::ops::Range;

use gpui::{
    App, Bounds, Context, EntityInputHandler, KeyDownEvent, KeyUpEvent, Keystroke,
    ModifiersChangedEvent, Pixels, UTF16Selection, Window, px, size,
};
use libghostty_vt::focus;
use libghostty_vt::key::{Action, Key, OptionAsAlt};
use libghostty_vt::terminal::ScrollViewport;
use multishell_core::shared::text::utf16_length;
use multishell_platform::{KeyMotion, discard_composition, moved_modifier_side, native_key};
use multishell_terminal::active_keybinds::ActiveKeybinds;
use multishell_terminal::composed_text::candidate_place;
use multishell_terminal::input::{
    HeldKeys, KeyChange, KeyInput, committed_key, is_left_to_input_handler, is_left_to_macos,
    is_unknown_key, key_input, option_as_alt_on_layout, types_text,
};

use super::connection::Connection;
use super::early_input::EarlyInput;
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

    /// A Mac's held arrow, Backspace or Escape comes back from the input handler as new presses.
    fn going_down(&mut self, pressed: &KeyInput, is_held: bool) -> Action {
        let was_down = self.held.press(pressed);
        match is_held || was_down && cfg!(target_os = "macos") {
            true => Action::Repeat,
            false => Action::Press,
        }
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
        let action = self.keyboard.going_down(&pressed, event.is_held);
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

    /// The key of `text`, which an input method that composes nothing passed on just as the key
    /// types it: GPUI gives such a key to the input method alone.
    fn passed_on_key(&self, text: &str, cx: &App) -> Option<KeyInput> {
        let native = native_key(KeyMotion::Down)?;
        if native.text.as_deref() != Some(text) {
            return None;
        }
        let key = KeyInput {
            modifiers: native.modifiers,
            is_caps_locked: self.keyboard.held.is_caps_locked(),
            is_right_option: self.keyboard.held.is_right_option_held(),
            ..committed_key(None, text)
        };
        Some(key.with_native(native, self.option_as_alt(InputSource::User, cx)))
    }

    fn is_unknown_key_being_pressed(&self, cx: &App) -> bool {
        native_key(KeyMotion::Down).is_some_and(|native| {
            let key = KeyInput::new(Key::Unidentified, native.modifiers);
            is_unknown_key(&key.with_native(native, self.option_as_alt(InputSource::User, cx)))
        })
    }

    /// Whether it was one, which the program is then told of as any other key.
    fn type_passed_on_key(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(pressed) = self.passed_on_key(text, cx) else {
            return false;
        };
        let input = self.remapped(&pressed);
        self.run_or_type(&pressed, &input, window, cx);
        true
    }

    fn run_or_type(
        &mut self,
        pressed: &KeyInput,
        remapped: &KeyInput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.run_bound_key(remapped, InputSource::User, window, cx) {
            let action = self.keyboard.going_down(pressed, false);
            let option_as_alt = self.option_as_alt(InputSource::User, cx);
            self.type_key(remapped, action, option_as_alt, cx);
        }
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
        self.run_or_type(&pressed, &input, window, cx);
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
        self.drop_composition_left_behind(window, cx);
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

    /// The window's one input context goes on composing wherever the keyboard goes in it. Text left
    /// for another app is kept for the return.
    fn drop_composition_left_behind(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.keyboard.preedit.is_some() && !self.focus_handle.is_focused(window) {
            self.keyboard.preedit = None;
            discard_composition(cx);
            cx.notify();
        }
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
            && self.settings.secures_input_at_password_prompts;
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
                self.send(report.into_iter().take(length).collect());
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
        if self.awaits_shell() {
            let input = input.clone();
            let key = EarlyInput::Key {
                input,
                action,
                option_as_alt,
            };
            self.keep_for_shell(key, cx);
            return;
        }
        let bytes = self.encoded(input, action, option_as_alt);
        let Some(screen) = self.screen.as_mut().filter(|_| !bytes.is_empty()) else {
            return;
        };
        if matches!(self.connection, Connection::FailedAtStart) {
            return cx.emit(TerminalPaneEvent::Exited);
        }
        if self.settings.typing_clears_selection || input.key == Key::Escape {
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

    /// Where in the window an input method puts its candidates.
    fn candidate_bounds(&self, range: Range<usize>) -> Option<Bounds<Pixels>> {
        let layout = self.layout?;
        let screen = self.screen.as_ref()?;
        let cursor = screen.cursor_wherever_scrolled()?;
        let composed = self.keyboard.preedit.as_deref().unwrap_or_default();
        let room = screen.size().columns.saturating_sub(cursor.column + 1);
        let place = candidate_place(composed, range, room);
        let cell = layout.cell;
        let column = f32::from(cursor.column) + place.offset;
        let origin = layout.grid_origin() + cell.offset_of(column, f32::from(cursor.row));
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
        Some(String::from_utf16_lossy(units.get(range)?))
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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was_composing = self.keyboard.preedit.take().is_some();
        self.keyboard.left_has_committed = was_composing && is_plain_left_being_pressed();
        // The input method's own key: a Tab or an Escape that ends what it composed, or Eisu.
        if is_lone_control(text) && (was_composing || self.is_unknown_key_being_pressed(cx)) {
            self.keyboard.let_through = None;
        } else if was_composing
            || self.keyboard.let_through.is_some()
            || !self.type_passed_on_key(text, window, cx)
        {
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
        if self.settings.typing_clears_selection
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
