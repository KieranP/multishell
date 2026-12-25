use std::collections::BTreeMap;

use super::key_trigger::KeyTrigger;
use super::keybind_action::KeybindAction;
use super::keybind_set::{Keybind, KeybindSet};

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
    ("performable:super+j", "scroll_to_selection"),
    ("super+arrow_up", "jump_to_prompt:-1"),
    ("super+arrow_down", "jump_to_prompt:1"),
    ("super+shift+arrow_up", "jump_to_prompt:-1"),
    ("super+shift+arrow_down", "jump_to_prompt:1"),
    ("performable:shift+arrow_left", "adjust_selection:left"),
    ("performable:shift+arrow_right", "adjust_selection:right"),
    ("performable:shift+arrow_up", "adjust_selection:up"),
    ("performable:shift+arrow_down", "adjust_selection:down"),
    ("performable:shift+page_up", "adjust_selection:page_up"),
    ("performable:shift+page_down", "adjust_selection:page_down"),
    ("performable:shift+home", "adjust_selection:home"),
    ("performable:shift+end", "adjust_selection:end"),
    ("performable:super+e", "search_selection"),
    ("super+shift+v", "paste_from_selection"),
    ("ctrl+shift+super+j", "write_screen_file:copy"),
    ("super+shift+j", "write_screen_file:paste"),
    ("super+shift+alt+j", "write_screen_file:open"),
    ("alt+arrow_left", "esc:b"),
    ("alt+arrow_right", "esc:f"),
    ("super+arrow_left", r"text:\x01"),
    ("super+arrow_right", r"text:\x05"),
    ("super+backspace", r"text:\x15"),
    ("super+=", "increase_font_size:1"),
    ("super++", "increase_font_size:1"),
    ("super+-", "decrease_font_size:1"),
    ("super+0", "reset_font_size"),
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
    ("ctrl+shift+arrow_up", "jump_to_prompt:-1"),
    ("ctrl+shift+arrow_down", "jump_to_prompt:1"),
    ("performable:shift+arrow_left", "adjust_selection:left"),
    ("performable:shift+arrow_right", "adjust_selection:right"),
    ("performable:shift+arrow_up", "adjust_selection:up"),
    ("performable:shift+arrow_down", "adjust_selection:down"),
    ("ctrl+shift+super+j", "write_screen_file:copy"),
    ("ctrl+shift+j", "write_screen_file:paste"),
    ("ctrl+shift+alt+j", "write_screen_file:open"),
    ("ctrl+=", "increase_font_size:1"),
    ("ctrl++", "increase_font_size:1"),
    ("ctrl+-", "decrease_font_size:1"),
    ("ctrl+0", "reset_font_size"),
];

/// The bindings a pane honours, a later binding of a trigger replacing one
/// before it.
#[derive(Clone, Debug, PartialEq)]
pub struct Keybinds {
    root: KeybindSet,
    /// Ghostty's key tables, whose keys act once an action activates one.
    tables: BTreeMap<String, KeybindSet>,
    /// What `chain=` adds to: the binding made last.
    last_bound: Option<BindingPlace>,
}

#[derive(Clone, Debug, PartialEq)]
struct BindingPlace {
    table: Option<String>,
    sequence: Vec<KeyTrigger>,
}

impl Default for Keybinds {
    fn default() -> Self {
        let mut keybinds = Self::none();
        for (trigger, action) in DEFAULTS {
            keybinds.apply(&format!("{trigger}={action}"));
        }
        keybinds.last_bound = None;
        keybinds
    }
}

impl Keybinds {
    fn none() -> Self {
        Self {
            root: KeybindSet::default(),
            tables: BTreeMap::new(),
            last_bound: None,
        }
    }

    /// One `keybind` value, `clear`, `table/`, `chain=action`, or a binding of
    /// the root's or a table's. `None` changes nothing.
    pub fn apply(&mut self, value: &str) -> Option<()> {
        if value == "clear" {
            *self = Self::none();
            return Some(());
        }
        if let Some(action) = value.strip_prefix("chain=") {
            return self.chain(KeybindAction::parse(action.trim_start())?);
        }
        let Some((table, binding)) = split_table(value) else {
            return self.apply_binding(None, value);
        };
        if binding.is_empty() {
            self.tables.insert(table.to_owned(), KeybindSet::default());
            self.last_bound = None;
            return Some(());
        }
        self.apply_binding(Some(table), binding)
    }

    fn chain(&mut self, action: KeybindAction) -> Option<()> {
        let place = self.last_bound.as_ref()?;
        let set = match &place.table {
            Some(table) => self.tables.get_mut(table)?,
            None => &mut self.root,
        };
        set.keybind_mut(&place.sequence)?.actions.push(action);
        Some(())
    }

    /// `global:` acts in every pane as `all:` does, and not outside the app.
    fn apply_binding(&mut self, table: Option<&str>, binding: &str) -> Option<()> {
        let (mut sequence_text, action_text) = split_binding(binding)?;
        let mut keybind = Keybind {
            actions: Vec::new(),
            is_performable: false,
            is_unconsumed: false,
            is_for_every_pane: false,
        };
        while let Some((prefix, rest)) = sequence_text.split_once(':') {
            match prefix {
                "all" | "global" => keybind.is_for_every_pane = true,
                "performable" => keybind.is_performable = true,
                "unconsumed" => keybind.is_unconsumed = true,
                _ => break,
            }
            sequence_text = rest;
        }
        let sequence = KeyTrigger::parse_sequence(sequence_text)?;
        if keybind.is_for_every_pane && sequence.len() > 1 {
            return None;
        }
        let action = match action_text {
            "unbind" => None,
            _ => Some(KeybindAction::parse(action_text)?),
        };
        let set = match table {
            Some(table) => self.tables.entry(table.to_owned()).or_default(),
            None => &mut self.root,
        };
        self.last_bound = match action {
            Some(action) => {
                keybind.actions.push(action);
                set.bind(&sequence, keybind);
                Some(BindingPlace {
                    table: table.map(str::to_owned),
                    sequence,
                })
            }
            None => {
                set.unbind(&sequence);
                None
            }
        };
        Some(())
    }

    pub(crate) fn root(&self) -> &KeybindSet {
        &self.root
    }

    pub(crate) fn table(&self, name: &str) -> Option<&KeybindSet> {
        self.tables.get(name)
    }
}

/// A table's name ends at a `/` before the first `=`, where no `+` or `>` says
/// the slash is a key's.
fn split_table(value: &str) -> Option<(&str, &str)> {
    let before_action = value.split_once('=').map_or(value, |(before, _)| before);
    let (table, _) = before_action.split_once('/')?;
    (!table.is_empty() && !table.contains(['+', '>'])).then(|| (table, &value[table.len() + 1..]))
}

/// The keys end at the first `=` that is not itself a key, which Ghostty
/// tells by the `+` or `=` after it.
fn split_binding(value: &str) -> Option<(&str, &str)> {
    let bytes = value.as_bytes();
    let at = (0..bytes.len()).find(|&index| {
        bytes[index] == b'=' && !matches!(bytes.get(index + 1), Some(b'+' | b'='))
    })?;
    Some((value[..at].trim(), value[at + 1..].trim_start()))
}

#[cfg(test)]
mod tests {
    use gpui::Keystroke;

    use super::*;
    use crate::config::keybind_set::Binding;
    use crate::input::key_input;

    fn keybinds(values: &[&str]) -> Keybinds {
        let mut keybinds = Keybinds::none();
        for value in values {
            assert!(keybinds.apply(value).is_some(), "{value}");
        }
        keybinds
    }

    fn keybind<'a>(set: &'a KeybindSet, keystroke: &'static str) -> Option<&'a Keybind> {
        let input = key_input(&Keystroke::parse(keystroke).unwrap()).unwrap();
        match set.binding_for_key(&input)? {
            Binding::Keybind(keybind) => Some(keybind),
            Binding::Leader(_) => None,
        }
    }

    fn actions(keybinds: &Keybinds, keystroke: &'static str) -> Vec<KeybindAction> {
        keybind(keybinds.root(), keystroke)
            .map(|keybind| keybind.actions.clone())
            .unwrap_or_default()
    }

    const SELECT_ALL: (&str, &str) = if cfg!(target_os = "macos") {
        ("super+a", "cmd-a")
    } else {
        ("ctrl+shift+a", "ctrl-shift-a")
    };

    #[test]
    fn a_users_binding_replaces_the_default_for_its_trigger() {
        let mut keybinds = Keybinds::default();
        let (trigger, keystroke) = SELECT_ALL;
        assert_eq!(actions(&keybinds, keystroke), [KeybindAction::SelectAll]);
        keybinds.apply(&format!("{trigger}=text:hello")).unwrap();
        assert_eq!(
            actions(&keybinds, keystroke),
            [KeybindAction::WriteBytes(b"hello".to_vec())]
        );
    }

    #[test]
    fn unbind_removes_a_default_and_clear_removes_them_and_the_tables() {
        let mut keybinds = Keybinds::default();
        let (trigger, keystroke) = SELECT_ALL;
        keybinds.apply(&format!("{trigger}=unbind")).unwrap();
        assert!(actions(&keybinds, keystroke).is_empty());
        keybinds.apply("moving/h=reset").unwrap();
        keybinds.apply("clear").unwrap();
        assert_eq!(keybinds, Keybinds::none());
    }

    #[test]
    fn every_default_is_one_this_build_reads() {
        let mut keybinds = Keybinds::none();
        for (trigger, action) in DEFAULTS {
            let value = format!("{trigger}={action}");
            assert!(keybinds.apply(&value).is_some(), "{value}");
        }
    }

    #[test]
    fn a_key_held_with_command_or_control_matches_though_it_types_no_text() {
        let keybinds = keybinds(&["super+c=select_all", "ctrl+shift+v=reset"]);
        assert_eq!(actions(&keybinds, "cmd-c"), [KeybindAction::SelectAll]);
        assert_eq!(actions(&keybinds, "ctrl-shift-v"), [KeybindAction::Reset]);
    }

    #[test]
    fn the_equals_key_can_be_bound_alone_or_in_a_sequence() {
        let mut keybinds = keybinds(&["ctrl+==reset", "ctrl+a>==reset", "==reset"]);
        assert_eq!(actions(&keybinds, "ctrl-="), [KeybindAction::Reset]);
        assert_eq!(actions(&keybinds, "="), [KeybindAction::Reset]);
        let sequence = KeyTrigger::parse_sequence("ctrl+a>=").unwrap();
        assert!(keybinds.root.keybind_mut(&sequence).is_some());
    }

    #[test]
    fn a_chain_adds_to_the_binding_before_it_wherever_that_is() {
        let mut keybinds = keybinds(&[
            "ctrl+a>n=reset",
            "chain=select_all",
            "moving/h=reset",
            "chain=clear_screen",
        ]);
        let sequence = KeyTrigger::parse_sequence("ctrl+a>n").unwrap();
        let chained = keybinds.root.keybind_mut(&sequence).unwrap();
        assert_eq!(
            chained.actions,
            [KeybindAction::Reset, KeybindAction::SelectAll]
        );
        let in_table = keybind(keybinds.table("moving").unwrap(), "h->h").unwrap();
        assert_eq!(
            in_table.actions,
            [KeybindAction::Reset, KeybindAction::ClearScreen]
        );
    }

    #[test]
    fn text_keeps_the_spaces_at_its_ends() {
        let keybinds = keybinds(&["ctrl+a=text: ls ", "chain=text:-a "]);
        assert_eq!(
            actions(&keybinds, "ctrl-a"),
            [b" ls ".as_slice(), b"-a "].map(|text| KeybindAction::WriteBytes(text.to_vec()))
        );
    }

    #[test]
    fn a_chain_after_no_binding_of_the_users_is_refused() {
        assert_eq!(Keybinds::default().apply("chain=reset"), None);
        let mut keybinds = keybinds(&["ctrl+a=reset", "ctrl+a=unbind"]);
        assert_eq!(keybinds.apply("chain=reset"), None);
        assert_eq!(keybinds.apply("chain=unbind"), None);
    }

    #[test]
    fn a_table_is_named_before_a_slash_that_is_no_key() {
        let mut keybinds = keybinds(&[
            "moving/ctrl+a>b=reset",
            "ctrl+/=reset",
            "/=select_all",
            "ctrl+b=text:/x",
        ]);
        assert_eq!(keybinds.tables.keys().collect::<Vec<_>>(), ["moving"]);
        assert_eq!(actions(&keybinds, "ctrl-/"), [KeybindAction::Reset]);
        assert_eq!(actions(&keybinds, "/"), [KeybindAction::SelectAll]);

        keybinds.apply("moving/").unwrap();
        assert_eq!(keybinds.table("moving"), Some(&KeybindSet::default()));
        assert_eq!(keybinds.apply("moving/chain=reset"), None);
    }

    #[test]
    fn prefixes_are_read_in_any_order_and_one_for_every_pane_takes_no_sequence() {
        let mut keybinds = keybinds(&[
            "unconsumed:performable:ctrl+a=reset",
            "moving/global:ctrl+b=reset",
        ]);
        let both = keybind(keybinds.root(), "ctrl-a").unwrap();
        assert!(both.is_unconsumed && both.is_performable && !both.is_for_every_pane);
        let global = keybind(keybinds.table("moving").unwrap(), "ctrl-b").unwrap();
        assert!(global.is_for_every_pane);
        assert_eq!(keybinds.apply("all:ctrl+a>b=reset"), None);
    }

    #[test]
    fn ghosttys_copy_paste_and_clear_defaults_are_performable() {
        let keybinds = Keybinds::default();
        let keys: &[&str] = if cfg!(target_os = "macos") {
            &["cmd-c", "cmd-v", "cmd-k"]
        } else {
            &["ctrl-shift-c", "ctrl-shift-v"]
        };
        for key in keys {
            assert!(keybind(keybinds.root(), key).unwrap().is_performable);
        }
    }

    #[test]
    fn a_binding_to_no_action_of_ghosttys_leaves_the_rest() {
        let mut keybinds = Keybinds::default();
        let before = keybinds.clone();
        assert_eq!(keybinds.apply("ctrl+t=make_tea"), None);
        assert_eq!(keybinds, before);
    }
}
