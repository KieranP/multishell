//! The keys a program was told went down, so each is told to it going up once:
//! under the Kitty keyboard protocol a program may ask for both.

use gpui::{Keystroke, Modifiers};
use libghostty_vt::key::{Action, Key};

use super::{KeyInput, physical_key};
use crate::platform::KeySide;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct KeyChange {
    pub(crate) input: KeyInput,
    pub(crate) action: Action,
}

#[derive(Debug, Default)]
pub(crate) struct HeldKeys {
    keys: Vec<KeyInput>,
    modifiers: Modifiers,
    is_caps_locked: bool,
}

struct ModifierKey {
    left: Key,
    right: Key,
    is_held: fn(&Modifiers) -> bool,
}

const MODIFIER_KEYS: [ModifierKey; 4] = [
    ModifierKey {
        left: Key::ShiftLeft,
        right: Key::ShiftRight,
        is_held: |held| held.shift,
    },
    ModifierKey {
        left: Key::ControlLeft,
        right: Key::ControlRight,
        is_held: |held| held.control,
    },
    ModifierKey {
        left: Key::AltLeft,
        right: Key::AltRight,
        is_held: |held| held.alt,
    },
    ModifierKey {
        left: Key::MetaLeft,
        right: Key::MetaRight,
        is_held: |held| held.platform,
    },
];

impl HeldKeys {
    pub(crate) fn is_caps_locked(&self) -> bool {
        self.is_caps_locked
    }

    /// Whether the Option key held is the right-hand one, as far as was heard.
    pub(crate) fn is_right_option_held(&self) -> bool {
        self.is_held(Key::AltRight)
    }

    pub(crate) fn is_held(&self, key: Key) -> bool {
        self.keys.iter().any(|held| held.key == key)
    }

    /// The modifiers already down as the keyboard arrives, pressed elsewhere.
    pub(crate) fn begin(&mut self, modifiers: Modifiers, is_caps_locked: bool) {
        self.modifiers = modifiers;
        self.is_caps_locked = is_caps_locked;
    }

    pub(crate) fn press(&mut self, input: &KeyInput) {
        if !self.keys.iter().any(|held| is_same_key(held, input)) {
            self.keys.push(input.clone());
        }
    }

    /// `None` for a key no program was told of. A symbol typed with Shift has
    /// another name once Shift is up, so one left unnamed is taken for it.
    pub(crate) fn release(&mut self, keystroke: &Keystroke) -> Option<KeyChange> {
        let (key, unshifted) = physical_key::from_gpui_name(&keystroke.key);
        let index = self
            .keys
            .iter()
            .position(|held| held.key == key && held.unshifted == unshifted)
            .or_else(|| {
                let is_unnamed = |held: &KeyInput| held.key == Key::Unidentified;
                self.keys.iter().position(is_unnamed)
            })?;
        let released = self.keys.remove(index);
        Some(self.going_up(released, keystroke.modifiers))
    }

    /// AppKit gives no view the release of a key pressed with Command, so
    /// those go up with it.
    pub(crate) fn change_modifiers(
        &mut self,
        modifiers: Modifiers,
        is_caps_locked: bool,
        side: KeySide,
    ) -> Vec<KeyChange> {
        let before = std::mem::replace(&mut self.modifiers, modifiers);
        let was_caps_locked = std::mem::replace(&mut self.is_caps_locked, is_caps_locked);
        let mut changes = Vec::new();
        if before.platform && !modifiers.platform {
            let with_command =
                |held: &mut KeyInput| held.modifiers.platform && !is_modifier(held.key);
            let released: Vec<KeyInput> = self.keys.extract_if(.., with_command).collect();
            changes.extend(released.into_iter().map(|it| self.going_up(it, modifiers)));
        }
        for modifier in &MODIFIER_KEYS {
            let is_down = (modifier.is_held)(&modifiers);
            if is_down && !(modifier.is_held)(&before) {
                let key = match side {
                    KeySide::Left => modifier.left,
                    KeySide::Right => modifier.right,
                };
                changes.push(self.going_down(key));
            } else if !is_down {
                let is_either =
                    |held: &mut KeyInput| held.key == modifier.left || held.key == modifier.right;
                let released: Vec<KeyInput> = self.keys.extract_if(.., is_either).collect();
                changes.extend(released.into_iter().map(|it| self.going_up(it, modifiers)));
            }
        }
        if is_caps_locked && !was_caps_locked {
            changes.push(self.going_down(Key::CapsLock));
        } else if was_caps_locked && !is_caps_locked {
            self.keys.retain(|held| held.key != Key::CapsLock);
            changes.push(self.going_up(self.modifier(Key::CapsLock), modifiers));
        }
        changes
    }

    /// The keyboard is leaving, so no later release will be heard.
    pub(crate) fn release_all(&mut self) -> Vec<KeyChange> {
        let held = std::mem::take(&mut self.keys);
        let (modifiers, keys): (Vec<_>, Vec<_>) =
            held.into_iter().partition(|held| is_modifier(held.key));
        let mut still_down = self.modifiers;
        let mut changes: Vec<KeyChange> = keys
            .into_iter()
            .map(|key| self.going_up(key, still_down))
            .collect();
        for modifier in modifiers {
            match modifier.key {
                Key::ShiftLeft | Key::ShiftRight => still_down.shift = false,
                Key::ControlLeft | Key::ControlRight => still_down.control = false,
                Key::AltLeft | Key::AltRight => still_down.alt = false,
                Key::MetaLeft | Key::MetaRight => still_down.platform = false,
                _ => continue,
            }
            changes.push(self.going_up(modifier, still_down));
        }
        self.modifiers = Modifiers::default();
        changes
    }

    fn going_down(&mut self, key: Key) -> KeyChange {
        let input = self.modifier(key);
        self.keys.push(input.clone());
        KeyChange {
            input,
            action: Action::Press,
        }
    }

    fn going_up(&self, held: KeyInput, modifiers: Modifiers) -> KeyChange {
        KeyChange {
            input: KeyInput {
                modifiers,
                text: None,
                is_caps_locked: self.is_caps_locked,
                ..held
            },
            action: Action::Release,
        }
    }

    fn modifier(&self, key: Key) -> KeyInput {
        KeyInput {
            key,
            modifiers: self.modifiers,
            text: None,
            unshifted: None,
            is_caps_locked: self.is_caps_locked,
            is_right_option: key == Key::AltRight || self.is_right_option_held(),
        }
    }
}

fn is_same_key(held: &KeyInput, pressed: &KeyInput) -> bool {
    held.key == pressed.key && held.unshifted == pressed.unshifted
}

fn is_modifier(key: Key) -> bool {
    key == Key::CapsLock
        || MODIFIER_KEYS
            .iter()
            .any(|modifier| key == modifier.left || key == modifier.right)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::input::key_input;

    fn told(changes: &[KeyChange]) -> Vec<(Key, Action)> {
        changes
            .iter()
            .map(|change| (change.input.key, change.action))
            .collect()
    }

    fn pressed(held: &mut HeldKeys, key: &'static str) {
        held.press(&key_input(&Keystroke::parse(key).unwrap()).unwrap());
    }

    #[test]
    fn a_right_hand_modifier_is_told_apart_and_goes_up_as_itself() {
        let mut held = HeldKeys::default();
        let down = held.change_modifiers(Modifiers::alt(), false, KeySide::Right);
        assert_eq!(told(&down), [(Key::AltRight, Action::Press)]);
        assert!(held.is_right_option_held());

        let up = held.change_modifiers(Modifiers::none(), false, KeySide::Left);

        assert_eq!(told(&up), [(Key::AltRight, Action::Release)]);
        assert!(!held.is_right_option_held());
    }

    #[test]
    fn a_modifier_held_since_before_the_keyboard_came_is_not_heard_going_up() {
        let mut held = HeldKeys::default();
        held.begin(Modifiers::command(), false);
        let both = Modifiers {
            shift: true,
            ..Modifiers::command()
        };

        let shift_down = held.change_modifiers(both, false, KeySide::Left);
        let command_up = held.change_modifiers(Modifiers::shift(), false, KeySide::Left);

        assert_eq!(told(&shift_down), [(Key::ShiftLeft, Action::Press)]);
        assert!(command_up.is_empty());
    }

    #[test]
    fn a_key_going_up_carries_the_modifiers_held_then_and_no_text() {
        let mut held = HeldKeys::default();
        pressed(&mut held, "shift-a->A");

        let up = held.release(&Keystroke::parse("a").unwrap()).unwrap();

        assert_eq!(up.input.key, Key::A);
        assert_eq!(up.input.modifiers, Modifiers::none());
        assert_eq!(up.input.text, None);
    }

    #[test]
    fn only_a_key_pressed_with_command_goes_up_with_it() {
        let mut held = HeldKeys::default();
        pressed(&mut held, "x");
        held.change_modifiers(Modifiers::command(), false, KeySide::Left);
        pressed(&mut held, "cmd-y");

        let up = held.change_modifiers(Modifiers::none(), false, KeySide::Left);

        let expected = [(Key::Y, Action::Release), (Key::MetaLeft, Action::Release)];
        assert_eq!(told(&up), expected);
        assert!(held.release(&Keystroke::parse("x").unwrap()).is_some());
    }
}
