//! What Shift makes of each key, as GPUI on a Mac gives that character in the
//! key's place, Shift dropped: `cmd-{`. See docs/design/shortcuts.md.

use std::ops::RangeInclusive;

use gpui::{App, Global, Keystroke, Modifiers};
use multishell_platform::{KeyMotion, key_character, native_key, only_character};

/// Carbon's codes for every key that types but the keypad's, whose digits
/// Shift leaves alone.
const TYPING_KEY_CODES: RangeInclusive<u16> = 0..=50;
/// Carbon's `kVK_ANSI_A`.
const A_KEY_CODE: u16 = 0;
/// X11's name for it, which no shortcut can hold.
const KEYPAD_ENTER: &str = "kp_enter";
/// Carbon's `kVK_ANSI_KeypadEnter`, which fn and Return give too.
const KEYPAD_ENTER_KEY_CODE: u16 = 0x4C;

struct ShiftedKey {
    unshifted: char,
    shifted: char,
}

/// Empty where the system does not say, as off macOS: every key then stays as GPUI gave it.
pub struct KeyboardLayout {
    with_command: Vec<ShiftedKey>,
    without_command: Vec<ShiftedKey>,
}

impl Global for KeyboardLayout {}

impl KeyboardLayout {
    /// By GPUI's own rules, as what it gives is matched: its `parse_keystroke`.
    fn new(character: impl Fn(u16, Modifiers) -> Option<char>) -> KeyboardLayout {
        let keys_with = |held: Modifiers| -> Vec<ShiftedKey> {
            TYPING_KEY_CODES
                .filter_map(|code| {
                    let unshifted = character(code, held)?;
                    let shifted = character(code, held | Modifiers::shift())
                        // Command may leave Shift unsaid, as a US layout's does.
                        .filter(|shifted| *shifted != unshifted)
                        .or_else(|| character(code, Modifiers::shift()))?;
                    let is_dropped = shifted != unshifted && !unshifted.is_ascii_lowercase();
                    is_dropped.then_some(ShiftedKey { unshifted, shifted })
                })
                .collect()
        };
        let types_latin = |held| character(A_KEY_CODE, held).is_none_or(|it| it.is_ascii());
        let always_uses_command =
            !types_latin(Modifiers::none()) && types_latin(Modifiers::command());
        KeyboardLayout {
            with_command: keys_with(Modifiers::command()),
            without_command: keys_with(match always_uses_command {
                true => Modifiers::command(),
                false => Modifiers::none(),
            }),
        }
    }

    fn keys(&self, held: Modifiers) -> &[ShiftedKey] {
        match held.platform {
            true => &self.with_command,
            false => &self.without_command,
        }
    }

    /// `held` as the window has it: one character can be on two keys, `/` on a
    /// German 7 with Shift and on the keypad without.
    fn pressed(&self, typed: &Keystroke, held: Modifiers) -> Keystroke {
        let mut pressed = typed.clone();
        if held.shift
            && !typed.modifiers.shift
            && let Some(character) = only_character(&typed.key)
            && let Some(key) = self
                .keys(typed.modifiers)
                .iter()
                .find(|it| it.shifted == character)
        {
            pressed.key = key.unshifted.to_string();
            pressed.modifiers.shift = true;
        }
        pressed
    }

    fn typed(&self, pressed: &Keystroke) -> Option<Keystroke> {
        let character = only_character(&pressed.key).filter(|_| pressed.modifiers.shift)?;
        let key = self
            .keys(pressed.modifiers)
            .iter()
            .find(|it| it.unshifted == character)?;
        let mut typed = pressed.clone();
        typed.key = key.shifted.to_string();
        typed.modifiers.shift = false;
        Some(typed)
    }
}

/// `bind_keys_again` runs once the layout is another, whose Shift makes other characters.
pub fn init(bind_keys_again: fn(&mut App), cx: &mut App) {
    cx.set_global(KeyboardLayout::new(key_character));
    cx.on_keyboard_layout_change(move |cx| {
        cx.set_global(KeyboardLayout::new(key_character));
        bind_keys_again(cx);
    })
    .detach();
}

fn is_keypad_enter_down() -> bool {
    native_key(KeyMotion::Down).is_some_and(|key| key.code == KEYPAD_ENTER_KEY_CODE)
}

/// The key itself with Shift, where `typed` is what Shift made of it, and the
/// keypad's Enter by a name of its own. Asked while the key is being handled.
pub fn pressed_key(typed: &Keystroke, held: Modifiers, cx: &App) -> Keystroke {
    if typed.key == "enter" && is_keypad_enter_down() {
        let mut keypad_enter = typed.clone();
        keypad_enter.key = KEYPAD_ENTER.to_owned();
        return keypad_enter;
    }
    match cx.try_global::<KeyboardLayout>() {
        Some(layout) => layout.pressed(typed, held),
        None => typed.clone(),
    }
}

/// The spelling GPUI matches when `keys`, `shift-cmd-[`, are typed, where it is another.
pub(crate) fn typed_spelling(keys: &str, cx: &App) -> Option<String> {
    let os = cx.platform_info().os;
    let pressed = Keystroke::parse_with_os(keys, os).ok()?;
    let typed = cx.try_global::<KeyboardLayout>()?.typed(&pressed)?;
    Some(typed.unparse(os))
}

/// A US keyboard's brackets, slash and 7, whose Shift Command leaves unsaid as macOS does.
#[cfg(any(test, feature = "test-support"))]
pub fn us_layout_for_test() -> KeyboardLayout {
    layout_for_test(&[('a', 'A'), ('[', '{'), ('/', '?'), ('7', '&')])
}

#[cfg(any(test, feature = "test-support"))]
fn layout_for_test(keys: &[(char, char)]) -> KeyboardLayout {
    KeyboardLayout::new(|code, held| {
        let (unshifted, shifted) = keys.get(usize::from(code))?;
        Some(match held.shift && !held.platform {
            true => *shifted,
            false => *unshifted,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pressed(layout: &KeyboardLayout, typed: &'static str, held: Modifiers) -> String {
        let typed = Keystroke::parse(typed).unwrap();
        layout
            .pressed(&typed, held)
            .unparse(gpui::OperatingSystem::Mac)
    }

    fn typed(layout: &KeyboardLayout, pressed: &'static str) -> Option<String> {
        let pressed = Keystroke::parse(pressed).unwrap();
        Some(layout.typed(&pressed)?.unparse(gpui::OperatingSystem::Mac))
    }

    #[test]
    fn the_character_shift_makes_is_its_key_with_shift_and_back() {
        let us = us_layout_for_test();
        let german = layout_for_test(&[('a', 'A'), ('7', '/'), ('ö', 'Ö')]);
        for (layout, given, key) in [
            (&us, "cmd-{", "cmd-shift-["),
            (&us, "ctrl-?", "ctrl-shift-/"),
            (&german, "cmd-/", "cmd-shift-7"),
            (&german, "cmd-Ö", "cmd-shift-ö"),
        ] {
            assert_eq!(pressed(layout, given, Modifiers::shift()), key);
            assert_eq!(typed(layout, key).as_deref(), Some(given));
        }
    }

    #[test]
    fn a_key_typed_without_shift_or_whose_shift_gpui_keeps_is_left_alone() {
        let german = layout_for_test(&[('a', 'A'), ('7', '/')]);
        assert_eq!(pressed(&german, "cmd-/", Modifiers::command()), "cmd-/");
        let held = Modifiers::command_shift();
        assert_eq!(pressed(&german, "cmd-shift-a", held), "cmd-shift-a");
        assert_eq!(pressed(&german, "cmd-shift-tab", held), "cmd-shift-tab");
        assert_eq!(typed(&german, "cmd-shift-a"), None);
        assert_eq!(typed(&german, "cmd-7"), None);
        assert_eq!(typed(&german, "cmd-shift-left"), None);
    }

    #[test]
    fn command_gives_its_own_characters_where_the_layout_has_them() {
        let dvorak_with_qwerty_command = KeyboardLayout::new(|code, held| {
            let characters = match (held.platform, held.shift) {
                (false, false) => ['a', '/'],
                (false, true) => ['A', '?'],
                (true, false) => ['a', '['],
                (true, true) => ['A', '{'],
            };
            characters.get(usize::from(code)).copied()
        });
        let layout = dvorak_with_qwerty_command;
        assert_eq!(typed(&layout, "cmd-shift-[").as_deref(), Some("cmd-{"));
        assert_eq!(typed(&layout, "ctrl-shift-/").as_deref(), Some("ctrl-?"));
        assert_eq!(typed(&layout, "ctrl-shift-["), None);
    }

    #[test]
    fn a_layout_without_latin_letters_gives_commands_characters_under_control_too() {
        let russian = KeyboardLayout::new(|code, held| {
            let characters = match (held.platform, held.shift) {
                (false, false) => ['ф', 'х'],
                (false, true) => ['Ф', 'Х'],
                (true, false) => ['a', '['],
                (true, true) => ['A', '{'],
            };
            characters.get(usize::from(code)).copied()
        });
        assert_eq!(typed(&russian, "ctrl-shift-[").as_deref(), Some("ctrl-{"));
    }
}
