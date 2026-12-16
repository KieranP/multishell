//! Where a pane's keys stand between presses: the sequence one has begun and
//! the key tables active, as Ghostty keeps them for each of its panes.

use super::config::{Binding, Keybind, KeybindSet, Keybinds};
use super::input::KeyInput;

/// Ghostty's own limit.
const MOST_ACTIVE_TABLES: usize = 8;

#[derive(Debug, Default)]
pub(crate) struct ActiveKeybinds {
    /// What may follow the keys pressed so far.
    sequence: Option<KeybindSet>,
    /// What those keys would have sent, for a sequence that comes to nothing.
    held_back: Vec<u8>,
    /// The innermost last.
    tables: Vec<ActiveTable>,
}

#[derive(Debug)]
struct ActiveTable {
    name: String,
    is_one_shot: bool,
}

#[derive(Debug, PartialEq)]
pub(crate) enum KeyMeaning {
    Unbound,
    /// It starts a sequence or goes on with one, so what it types is held back.
    Leads,
    /// It is no part of the sequence, which is typed as it was pressed.
    BreaksSequence,
    /// It and the sequence it broke come to nothing at all.
    Ignored,
    Bound(Keybind),
}

impl ActiveKeybinds {
    pub(crate) fn read_key(&mut self, keybinds: &Keybinds, input: &KeyInput) -> KeyMeaning {
        let binding = match self.sequence.take() {
            Some(sequence) => match sequence.binding_for_key(input) {
                Some(binding) => binding.clone(),
                None if self.ignores_unbound_keys(keybinds) => {
                    self.held_back.clear();
                    return KeyMeaning::Ignored;
                }
                None => return KeyMeaning::BreaksSequence,
            },
            None => match self.binding_outside_sequence(keybinds, input) {
                Some(binding) => binding,
                None => return KeyMeaning::Unbound,
            },
        };
        match binding {
            Binding::Leader(sequence) => {
                self.sequence = Some(sequence);
                KeyMeaning::Leads
            }
            Binding::Keybind(keybind) => KeyMeaning::Bound(keybind),
        }
    }

    /// The innermost table that binds the key does, then the root. A one-shot
    /// table is left by the first key it binds, as it is found.
    fn binding_outside_sequence(
        &mut self,
        keybinds: &Keybinds,
        input: &KeyInput,
    ) -> Option<Binding> {
        for index in (0..self.tables.len()).rev() {
            let table = &self.tables[index];
            let binding = keybinds
                .table(&table.name)
                .and_then(|table| table.binding_for_key(input));
            if let Some(binding) = binding.cloned() {
                if table.is_one_shot && index + 1 == self.tables.len() {
                    self.tables.pop();
                }
                return Some(binding);
            }
        }
        keybinds.root().binding_for_key(input).cloned()
    }

    fn ignores_unbound_keys(&self, keybinds: &Keybinds) -> bool {
        let mut tables = self.tables.iter().rev();
        tables
            .find_map(|table| keybinds.table(&table.name)?.ignores_unbound_keys())
            .or_else(|| keybinds.root().ignores_unbound_keys())
            .unwrap_or(false)
    }

    /// Whether a sequence begun or a table active names the key, which is then
    /// this pane's before it is one of the app's own.
    pub(crate) fn takes_before_app(&self, keybinds: &Keybinds, input: &KeyInput) -> bool {
        if let Some(sequence) = &self.sequence {
            return sequence.names(input);
        }
        let mut tables = self.tables.iter();
        tables.any(|table| {
            let table = keybinds.table(&table.name);
            table.is_some_and(|table| table.names(input))
        })
    }

    pub(crate) fn hold_back(&mut self, bytes: Vec<u8>) {
        self.held_back.extend(bytes);
    }

    /// The sequence is over, and this is what its keys would have sent.
    pub(crate) fn end_sequence(&mut self) -> Vec<u8> {
        self.sequence = None;
        std::mem::take(&mut self.held_back)
    }

    /// `false` for a table the file has none of, or the innermost already.
    pub(crate) fn activate_table(
        &mut self,
        keybinds: &Keybinds,
        name: String,
        is_one_shot: bool,
    ) -> bool {
        let is_innermost = self.tables.last().is_some_and(|table| table.name == name);
        if keybinds.table(&name).is_none()
            || is_innermost
            || self.tables.len() >= MOST_ACTIVE_TABLES
        {
            return false;
        }
        self.tables.push(ActiveTable { name, is_one_shot });
        true
    }

    pub(crate) fn deactivate_table(&mut self) -> bool {
        self.tables.pop().is_some()
    }

    pub(crate) fn deactivate_all_tables(&mut self) -> bool {
        let had_any = !self.tables.is_empty();
        self.tables.clear();
        had_any
    }
}

#[cfg(test)]
mod tests {
    use gpui::Keystroke;

    use super::*;
    use crate::terminal::input::key_input;

    fn keybinds(values: &[&str]) -> Keybinds {
        let mut keybinds = Keybinds::default();
        for value in values {
            keybinds.apply(value).unwrap();
        }
        keybinds
    }

    fn pressed(keystroke: &'static str) -> KeyInput {
        key_input(&Keystroke::parse(keystroke).unwrap()).unwrap()
    }

    #[test]
    fn a_table_is_searched_after_the_one_activated_over_it_and_before_the_root() {
        let keybinds = keybinds(&["outer/b=reset", "inner/a=reset", "b=select_all"]);
        let mut active = ActiveKeybinds::default();
        assert!(active.activate_table(&keybinds, "outer".to_owned(), false));
        assert!(active.activate_table(&keybinds, "inner".to_owned(), false));

        let in_tables = active.read_key(&keybinds, &pressed("b"));
        active.deactivate_all_tables();
        let in_root = active.read_key(&keybinds, &pressed("b"));

        assert!(matches!(in_tables, KeyMeaning::Bound(_)));
        assert!(matches!(in_root, KeyMeaning::Bound(_)));
        assert_ne!(in_tables, in_root);
    }

    #[test]
    fn a_table_is_activated_again_only_over_another() {
        let keybinds = keybinds(&["a/x=reset", "b/x=reset"]);
        let mut active = ActiveKeybinds::default();
        let mut activate = |name: &str| active.activate_table(&keybinds, name.to_owned(), false);
        assert!(!activate("missing"));
        assert!(activate("a"));
        assert!(!activate("a"));
        assert!(activate("b"));
        assert!(activate("a"));
    }

    #[test]
    fn no_more_than_eight_tables_are_active_at_once() {
        let keybinds = keybinds(&["a/x=reset", "b/x=reset"]);
        let mut active = ActiveKeybinds::default();
        let activated = ["a", "b"]
            .into_iter()
            .cycle()
            .take(20)
            .filter(|name| active.activate_table(&keybinds, (*name).to_owned(), false));
        assert_eq!(activated.count(), MOST_ACTIVE_TABLES);
    }

    #[test]
    fn a_one_shot_table_under_another_stays() {
        let keybinds = keybinds(&["once/a=reset", "over/b=reset"]);
        let mut active = ActiveKeybinds::default();
        active.activate_table(&keybinds, "once".to_owned(), true);
        active.activate_table(&keybinds, "over".to_owned(), false);

        active.read_key(&keybinds, &pressed("a"));
        active.deactivate_table();

        assert!(active.deactivate_table());
    }

    #[test]
    fn the_innermost_catch_all_says_whether_a_broken_sequence_is_dropped() {
        let keybinds = keybinds(&[
            "catch_all=ignore",
            "a>b=reset",
            "typing/catch_all=text:x",
            "typing/a>b=reset",
        ]);
        let mut active = ActiveKeybinds::default();
        active.read_key(&keybinds, &pressed("a"));
        assert_eq!(
            active.read_key(&keybinds, &pressed("z")),
            KeyMeaning::Ignored
        );

        active.activate_table(&keybinds, "typing".to_owned(), false);
        active.read_key(&keybinds, &pressed("a"));
        assert_eq!(
            active.read_key(&keybinds, &pressed("z")),
            KeyMeaning::BreaksSequence
        );
    }
}
