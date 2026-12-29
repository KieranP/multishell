//! Which panes want the keyboard kept from other apps. The system has one switch
//! for all of them, so it is on while any pane wants it.

use std::collections::HashSet;

use gpui::{App, EntityId, Global};
use multishell_platform::SecureKeyboard;

struct SecureEntry {
    wanting: HashSet<EntityId>,
    keyboard: SecureKeyboard,
}

impl Default for SecureEntry {
    fn default() -> SecureEntry {
        SecureEntry {
            wanting: HashSet::new(),
            keyboard: SecureKeyboard::of_the_system(),
        }
    }
}

impl Global for SecureEntry {}

impl SecureEntry {
    fn follow(&mut self, pane: EntityId, is_wanted: bool) {
        match is_wanted {
            true => self.wanting.insert(pane),
            false => self.wanting.remove(&pane),
        };
        self.keyboard.set_on(!self.wanting.is_empty());
    }
}

/// The process ends without dropping what `cx` holds.
pub(super) fn give_up_at_quit(cx: &mut App) {
    cx.on_app_quit(|cx| {
        *cx.default_global::<SecureEntry>() = SecureEntry::default();
        async {}
    })
    .detach();
}

pub(super) fn follow(pane: EntityId, is_wanted: bool, cx: &mut App) {
    cx.default_global::<SecureEntry>().follow(pane, is_wanted);
}

#[cfg(test)]
pub(super) fn is_on_for_test(cx: &App) -> bool {
    cx.try_global::<SecureEntry>()
        .is_some_and(|entry| entry.keyboard.is_on())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_on_while_the_keyboard_passes_between_two_panes_at_a_prompt() {
        let (first, second) = (EntityId::from(1), EntityId::from(2));
        let mut entry = SecureEntry::default();
        entry.follow(first, true);

        entry.follow(second, true);
        entry.follow(first, false);
        let after_passing = entry.keyboard.is_on();
        entry.follow(second, false);

        assert!(after_passing);
        assert!(!entry.keyboard.is_on());
    }
}
