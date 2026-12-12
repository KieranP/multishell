use gpui::Modifiers;
use libghostty_vt::key::Key;

use super::key_trigger::KeyTrigger;
use super::keybind_action::KeybindAction;
use crate::terminal::input::KeyInput;

/// Ghostty's own bindings for what a pane does, before the user's. A combo
/// the app binds never reaches these: GPUI runs its actions first.
#[cfg(target_os = "macos")]
const DEFAULTS: &[(&str, &str)] = &[
    ("performable:super+c", "copy_to_clipboard"),
    ("performable:super+v", "paste_from_clipboard"),
    ("super+a", "select_all"),
    ("performable:super+k", "clear_screen"),
    ("super+home", "scroll_to_top"),
    ("super+end", "scroll_to_bottom"),
    ("super+page_up", "scroll_page_up"),
    ("super+page_down", "scroll_page_down"),
    ("super+arrow_up", "jump_to_prompt:-1"),
    ("super+arrow_down", "jump_to_prompt:1"),
    ("alt+arrow_left", "esc:b"),
    ("alt+arrow_right", "esc:f"),
    ("super+arrow_left", r"text:\x01"),
    ("super+arrow_right", r"text:\x05"),
    ("super+backspace", r"text:\x15"),
    ("super+equal", "increase_font_size:1"),
    ("super+plus", "increase_font_size:1"),
    ("super+minus", "decrease_font_size:1"),
    ("super+zero", "reset_font_size"),
];

#[cfg(not(target_os = "macos"))]
const DEFAULTS: &[(&str, &str)] = &[
    ("performable:ctrl+shift+c", "copy_to_clipboard"),
    ("performable:ctrl+shift+v", "paste_from_clipboard"),
    ("ctrl+shift+a", "select_all"),
    ("shift+insert", "paste_from_selection"),
    ("ctrl+insert", "copy_to_clipboard"),
    ("shift+home", "scroll_to_top"),
    ("shift+end", "scroll_to_bottom"),
    ("shift+page_up", "scroll_page_up"),
    ("shift+page_down", "scroll_page_down"),
    ("ctrl+shift+page_up", "jump_to_prompt:-1"),
    ("ctrl+shift+page_down", "jump_to_prompt:1"),
    ("ctrl+equal", "increase_font_size:1"),
    ("ctrl+plus", "increase_font_size:1"),
    ("ctrl+minus", "decrease_font_size:1"),
    ("ctrl+zero", "reset_font_size"),
];

/// The bindings a pane honours, a later binding of a trigger replacing one
/// before it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Keybinds {
    bindings: Vec<Keybind>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Keybind {
    trigger: KeyTrigger,
    pub(crate) action: KeybindAction,
    /// Ghostty's `performable:`: where the action cannot act, as a copy
    /// with nothing selected, the key goes to the program instead.
    is_performable: bool,
    /// Ghostty's `unconsumed:`: the program gets the key as well.
    is_unconsumed: bool,
}

impl Keybind {
    pub(crate) fn lets_key_through(&self, performed: bool) -> bool {
        self.is_unconsumed || (self.is_performable && !performed)
    }
}

impl Default for Keybinds {
    fn default() -> Self {
        let mut keybinds = Self {
            bindings: Vec::new(),
        };
        for (trigger, action) in DEFAULTS {
            keybinds.apply(&format!("{trigger}={action}"));
        }
        keybinds
    }
}

impl Keybinds {
    /// One `keybind` value, `clear`, `trigger=unbind` or `trigger=action`;
    /// `all:` reads as plain, a pane having no others. `None` changes nothing.
    pub(crate) fn apply(&mut self, value: &str) -> Option<()> {
        if value == "clear" {
            self.bindings.clear();
            return Some(());
        }
        let (trigger_text, action_text) = split_binding(value)?;
        let mut trigger_text = trigger_text;
        let mut is_performable = false;
        let mut is_unconsumed = false;
        loop {
            match trigger_text.split_once(':') {
                Some(("all", rest)) => trigger_text = rest,
                Some(("performable", rest)) => (is_performable, trigger_text) = (true, rest),
                Some(("unconsumed", rest)) => (is_unconsumed, trigger_text) = (true, rest),
                Some(("global", _)) => return None,
                _ => break,
            }
        }
        let trigger = KeyTrigger::parse(trigger_text)?;
        let action = match action_text {
            "unbind" => None,
            _ => Some(KeybindAction::parse(action_text)?),
        };
        self.bindings.retain(|bound| bound.trigger != trigger);
        self.bindings.extend(action.map(|action| Keybind {
            trigger,
            action,
            is_performable,
            is_unconsumed,
        }));
        Some(())
    }

    /// Ghostty matches a character trigger on the key's unshifted character,
    /// as Cmd and Ctrl keys type no text.
    pub(crate) fn binding_for_key(&self, input: &KeyInput) -> Option<&Keybind> {
        self.binding_for(input.modifiers, input.key, input.unshifted)
    }

    fn binding_for(&self, modifiers: Modifiers, key: Key, typed: Option<char>) -> Option<&Keybind> {
        self.bindings
            .iter()
            .find(|binding| binding.trigger.matches(modifiers, key, typed))
    }

    #[cfg(test)]
    fn action_for(
        &self,
        modifiers: Modifiers,
        key: Key,
        typed: Option<char>,
    ) -> Option<&KeybindAction> {
        self.binding_for(modifiers, key, typed)
            .map(|binding| &binding.action)
    }
}

/// The trigger ends at the first `=` that is not itself the trigger's key.
fn split_binding(value: &str) -> Option<(&str, &str)> {
    let bytes = value.as_bytes();
    let at = (1..bytes.len()).find(|&index| bytes[index] == b'=' && bytes[index - 1] != b'+')?;
    Some((value[..at].trim(), value[at + 1..].trim()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::input::key_input;

    fn modifiers(platform: bool, control: bool, shift: bool) -> Modifiers {
        Modifiers {
            platform,
            control,
            shift,
            ..Modifiers::default()
        }
    }

    #[test]
    fn a_users_binding_replaces_the_default_for_its_trigger() {
        let mut keybinds = Keybinds::default();
        let (select_all, platform) = if cfg!(target_os = "macos") {
            ("super+a", modifiers(true, false, false))
        } else {
            ("ctrl+shift+a", modifiers(false, true, true))
        };
        assert_eq!(
            keybinds.action_for(platform, Key::A, Some('a')),
            Some(&KeybindAction::SelectAll)
        );
        let count = keybinds.bindings.len();
        keybinds.apply(&format!("{select_all}=text:hello")).unwrap();
        assert_eq!(
            keybinds.action_for(platform, Key::A, Some('a')),
            Some(&KeybindAction::WriteBytes(b"hello".to_vec()))
        );
        assert_eq!(keybinds.bindings.len(), count);
    }

    #[test]
    fn unbind_removes_a_default_and_clear_removes_them_all() {
        let mut keybinds = Keybinds::default();
        let copy = if cfg!(target_os = "macos") {
            ("super+c", modifiers(true, false, false))
        } else {
            ("ctrl+shift+c", modifiers(false, true, true))
        };
        keybinds.apply(&format!("{}=unbind", copy.0)).unwrap();
        assert_eq!(keybinds.action_for(copy.1, Key::C, Some('c')), None);
        keybinds.apply("clear").unwrap();
        assert!(keybinds.bindings.is_empty());
    }

    #[test]
    fn prefixed_bindings_are_read_and_global_ones_are_not() {
        let mut keybinds = Keybinds { bindings: vec![] };
        keybinds.apply("unconsumed:ctrl+a=reset").unwrap();
        assert_eq!(keybinds.bindings.len(), 1);
        assert_eq!(keybinds.apply("global:ctrl+b=reset"), None);
        assert_eq!(keybinds.bindings.len(), 1);
    }

    #[test]
    fn a_character_trigger_matches_a_key_held_with_command_which_types_no_text() {
        let mut keybinds = Keybinds { bindings: vec![] };
        keybinds.apply("super+c=copy_to_clipboard").unwrap();
        keybinds.apply("ctrl+shift+v=paste_from_clipboard").unwrap();
        let command_c = key_input(&gpui::Keystroke::parse("cmd-c").unwrap()).unwrap();
        let control_shift_v = key_input(&gpui::Keystroke::parse("ctrl-shift-v").unwrap()).unwrap();
        assert_eq!(
            keybinds.binding_for_key(&command_c).map(|b| &b.action),
            Some(&KeybindAction::CopyToClipboard)
        );
        assert_eq!(
            keybinds
                .binding_for_key(&control_shift_v)
                .map(|b| &b.action),
            Some(&KeybindAction::PasteFromClipboard)
        );
    }

    #[test]
    fn the_equals_key_can_be_bound() {
        let mut keybinds = Keybinds { bindings: vec![] };
        keybinds.apply("ctrl+==reset").unwrap();
        assert_eq!(
            keybinds.action_for(modifiers(false, true, false), Key::Equal, Some('=')),
            Some(&KeybindAction::Reset)
        );
    }

    #[test]
    fn a_performable_binding_that_could_not_act_lets_its_key_through() {
        let mut keybinds = Keybinds { bindings: vec![] };
        keybinds.apply("performable:ctrl+k=clear_screen").unwrap();
        let binding = keybinds.binding_for(modifiers(false, true, false), Key::K, Some('k'));
        let binding = binding.unwrap();
        assert!(binding.lets_key_through(false));
        assert!(!binding.lets_key_through(true));
    }

    #[test]
    fn an_unconsumed_binding_acts_and_lets_its_key_through() {
        let mut keybinds = Keybinds { bindings: vec![] };
        keybinds.apply("unconsumed:ctrl+k=clear_screen").unwrap();
        let binding = keybinds.binding_for(modifiers(false, true, false), Key::K, Some('k'));
        assert!(binding.unwrap().lets_key_through(true));
    }

    #[test]
    fn ghosttys_copy_paste_and_clear_defaults_are_performable() {
        let keybinds = Keybinds::default();
        let performable: Vec<&KeybindAction> = keybinds
            .bindings
            .iter()
            .filter(|binding| binding.lets_key_through(false))
            .map(|binding| &binding.action)
            .collect();
        let mut expected = vec![
            &KeybindAction::CopyToClipboard,
            &KeybindAction::PasteFromClipboard,
        ];
        if cfg!(target_os = "macos") {
            expected.push(&KeybindAction::ClearScreen);
        }
        assert_eq!(performable, expected);
    }

    #[test]
    fn a_binding_with_an_unknown_action_leaves_the_rest() {
        let mut keybinds = Keybinds::default();
        let before = keybinds.clone();
        assert_eq!(keybinds.apply("ctrl+t=new_tab"), None);
        assert_eq!(keybinds, before);
    }
}
