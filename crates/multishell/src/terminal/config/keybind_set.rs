//! One table of bindings: each trigger's action, or the keys that may follow it.

use super::key_trigger::KeyTrigger;
use super::keybind_action::KeybindAction;
use crate::terminal::input::KeyInput;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Keybind {
    /// More than one where `chain=` added to it.
    pub(crate) actions: Vec<KeybindAction>,
    /// Ghostty's `performable:`: where no action could act, as a copy with
    /// nothing selected, the key goes to the program instead.
    pub(super) is_performable: bool,
    /// Ghostty's `unconsumed:`: the program gets the key as well.
    pub(super) is_unconsumed: bool,
    /// Ghostty's `all:`.
    pub(crate) is_for_every_pane: bool,
}

impl Keybind {
    pub(crate) fn lets_key_through(&self, performed: bool) -> bool {
        if self.is_for_every_pane || (performed && self.ignores_key()) {
            return false;
        }
        self.is_unconsumed || (self.is_performable && !performed)
    }

    fn ignores_key(&self) -> bool {
        self.actions.contains(&KeybindAction::Ignore)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Binding {
    Leader(KeybindSet),
    Keybind(Keybind),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct KeybindSet {
    bindings: Vec<(KeyTrigger, Binding)>,
}

impl KeybindSet {
    /// What a key does here, a catch-all only where nothing names it.
    pub(crate) fn binding_for_key(&self, input: &KeyInput) -> Option<&Binding> {
        self.binding_naming(input).or_else(|| {
            let catching = KeyTrigger::catching(input);
            catching.iter().find_map(|trigger| self.get(trigger))
        })
    }

    pub(crate) fn names(&self, input: &KeyInput) -> bool {
        self.binding_naming(input).is_some()
    }

    fn binding_naming(&self, input: &KeyInput) -> Option<&Binding> {
        KeyTrigger::naming(input).find_map(|trigger| self.get(&trigger))
    }

    /// Whether a plain `catch_all` ignores its keys; `None` without one.
    pub(crate) fn ignores_unbound_keys(&self) -> Option<bool> {
        self.get(&KeyTrigger::CATCH_ALL)
            .map(|binding| matches!(binding, Binding::Keybind(keybind) if keybind.ignores_key()))
    }

    fn get(&self, trigger: &KeyTrigger) -> Option<&Binding> {
        let bound = self.bindings.iter().find(|(bound, _)| bound == trigger);
        bound.map(|(_, binding)| binding)
    }

    fn get_mut(&mut self, trigger: &KeyTrigger) -> Option<&mut Binding> {
        let bound = self.bindings.iter_mut().find(|(bound, _)| bound == trigger);
        bound.map(|(_, binding)| binding)
    }

    fn put(&mut self, trigger: KeyTrigger, binding: Binding) {
        self.remove(&trigger);
        self.bindings.push((trigger, binding));
    }

    fn remove(&mut self, trigger: &KeyTrigger) {
        self.bindings.retain(|(bound, _)| bound != trigger);
    }

    /// A key that led a sequence leads no longer once bound alone, and one
    /// bound alone gives that up to lead one.
    pub(super) fn bind(&mut self, sequence: &[KeyTrigger], keybind: Keybind) {
        match sequence {
            [] => {}
            [last] => self.put(*last, Binding::Keybind(keybind)),
            [leader, rest @ ..] => {
                if let Some(Binding::Leader(next)) = self.get_mut(leader) {
                    return next.bind(rest, keybind);
                }
                let mut next = KeybindSet::default();
                next.bind(rest, keybind);
                self.put(*leader, Binding::Leader(next));
            }
        }
    }

    /// A leader goes with the last of its sequences.
    pub(super) fn unbind(&mut self, sequence: &[KeyTrigger]) {
        match sequence {
            [] => {}
            [last] => self.remove(last),
            [leader, rest @ ..] => {
                if let Some(Binding::Leader(next)) = self.get_mut(leader) {
                    next.unbind(rest);
                    if next.bindings.is_empty() {
                        self.remove(leader);
                    }
                }
            }
        }
    }

    pub(super) fn keybind_mut(&mut self, sequence: &[KeyTrigger]) -> Option<&mut Keybind> {
        let (first, rest) = sequence.split_first()?;
        match self.get_mut(first)? {
            Binding::Leader(next) => next.keybind_mut(rest),
            Binding::Keybind(keybind) => rest.is_empty().then_some(keybind),
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::Keystroke;

    use super::*;
    use crate::terminal::input::key_input;

    fn writing(text: &str) -> Keybind {
        Keybind {
            actions: vec![KeybindAction::WriteBytes(text.as_bytes().to_vec())],
            is_performable: false,
            is_unconsumed: false,
            is_for_every_pane: false,
        }
    }

    fn set(bindings: &[(&str, &str)]) -> KeybindSet {
        let mut set = KeybindSet::default();
        for (sequence, text) in bindings {
            set.bind(&sequence_of(sequence), writing(text));
        }
        set
    }

    fn sequence_of(text: &str) -> Vec<KeyTrigger> {
        KeyTrigger::parse_sequence(text).unwrap()
    }

    fn does(set: &KeybindSet, keystroke: &'static str) -> Option<String> {
        let input = key_input(&Keystroke::parse(keystroke).unwrap()).unwrap();
        match set.binding_for_key(&input)? {
            Binding::Leader(_) => Some("leads".to_owned()),
            Binding::Keybind(keybind) => match keybind.actions.first()? {
                KeybindAction::WriteBytes(text) => String::from_utf8(text.clone()).ok(),
                other => Some(format!("{other:?}")),
            },
        }
    }

    #[test]
    fn a_key_is_bound_by_its_place_before_the_character_it_types() {
        let set = set(&[("a", "typed"), ("key_a", "place")]);
        assert_eq!(does(&set, "a->a").as_deref(), Some("place"));
    }

    #[test]
    fn a_catch_all_takes_what_nothing_names_one_with_the_modifiers_first() {
        let set = set(&[
            ("catch_all", "any"),
            ("ctrl+catch_all", "control"),
            ("ctrl+a", "named"),
        ]);
        assert_eq!(does(&set, "ctrl-a").as_deref(), Some("named"));
        assert_eq!(does(&set, "ctrl-b").as_deref(), Some("control"));
        assert_eq!(does(&set, "alt-b").as_deref(), Some("any"));
    }

    #[test]
    fn a_sequence_takes_its_leader_from_a_binding_and_a_binding_takes_it_back() {
        let mut set = set(&[("ctrl+a", "alone"), ("ctrl+a>n", "n"), ("ctrl+a>t", "t")]);
        assert_eq!(does(&set, "ctrl-a").as_deref(), Some("leads"));
        assert!(set.keybind_mut(&sequence_of("ctrl+a>n")).is_some());

        set.bind(&sequence_of("ctrl+a"), writing("alone"));

        assert_eq!(does(&set, "ctrl-a").as_deref(), Some("alone"));
        assert!(set.keybind_mut(&sequence_of("ctrl+a>n")).is_none());
    }

    #[test]
    fn unbinding_a_sequence_keeps_its_leader_until_the_last_is_gone() {
        let mut set = set(&[("ctrl+a>n", "n"), ("ctrl+a>t", "t")]);
        set.unbind(&sequence_of("ctrl+a>n"));
        assert_eq!(does(&set, "ctrl-a").as_deref(), Some("leads"));

        set.unbind(&sequence_of("ctrl+a>t"));
        assert_eq!(does(&set, "ctrl-a"), None);
    }

    #[test]
    fn unbinding_a_sequence_never_bound_leaves_the_key_it_would_start_with() {
        let mut set = set(&[("ctrl+a", "alone")]);
        set.unbind(&sequence_of("ctrl+a>n"));
        assert_eq!(does(&set, "ctrl-a").as_deref(), Some("alone"));
    }

    #[test]
    fn a_performable_key_that_could_not_act_and_an_unconsumed_one_go_through() {
        let performable = Keybind {
            is_performable: true,
            ..writing("")
        };
        assert!(performable.lets_key_through(false));
        assert!(!performable.lets_key_through(true));
        let unconsumed = Keybind {
            is_unconsumed: true,
            ..writing("")
        };
        assert!(unconsumed.lets_key_through(true));
        let for_every_pane = Keybind {
            is_for_every_pane: true,
            ..unconsumed
        };
        assert!(!for_every_pane.lets_key_through(true));
    }
}
