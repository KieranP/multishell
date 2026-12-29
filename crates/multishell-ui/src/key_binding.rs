//! Binds keys to actions, everywhere or in a key context: by their spelling, and by what Shift
//! makes of it.

use std::rc::Rc;

use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate, Keystroke};
use multishell_core::process_log::log_error;

use crate::keyboard_layout;

/// Keys as GPUI spells them and the action they run.
pub type Shortcut = (&'static str, Box<dyn Action>);
/// One the user may have changed.
pub type OwnedShortcut = (String, Box<dyn Action>);

/// The keys of a sheet's Cancel: Escape, and on a Mac ⌘. too, which AppKit takes as Escape.
pub fn cancel_shortcuts(cancel: impl Action) -> Vec<Shortcut> {
    let mut shortcuts: Vec<Shortcut> = vec![("escape", cancel.boxed_clone())];
    if cfg!(target_os = "macos") {
        shortcuts.push(("cmd-.", Box::new(cancel)));
    }
    shortcuts
}

pub fn is_escape_alone(keystroke: &Keystroke) -> bool {
    keystroke.key == "escape" && !keystroke.modifiers.modified()
}

/// Binds each shortcut where the focused view's key context matches
/// `context`, `TextField` or `QuickSwitcher > TextField`.
pub fn bind_keys_in<K: AsRef<str>>(
    context: &str,
    shortcuts: Vec<(K, Box<dyn Action>)>,
    cx: &mut App,
) {
    match KeyBindingContextPredicate::parse(context) {
        Ok(predicate) => bind_keys_where(Some(Rc::new(predicate)), shortcuts, cx),
        Err(error) => log_error(&format!("reading the key context {context}"), &error),
    }
}

/// Everywhere for no `predicate`.
pub fn bind_keys_where<K: AsRef<str>>(
    predicate: Option<Rc<KeyBindingContextPredicate>>,
    shortcuts: Vec<(K, Box<dyn Action>)>,
    cx: &mut App,
) {
    for (keys, action) in shortcuts {
        let keys = keys.as_ref();
        let typed = keyboard_layout::typed_spelling(keys, cx);
        let typed = typed.map(|keys| (keys, action.boxed_clone()));
        // The key itself comes first, as a menu draws an action's first.
        bind_key(keys, action, predicate.clone(), cx);
        if let Some((keys, action)) = typed {
            bind_key(&keys, action, predicate.clone(), cx);
        }
    }
}

fn bind_key(
    keys: &str,
    action: Box<dyn Action>,
    predicate: Option<Rc<KeyBindingContextPredicate>>,
    cx: &mut App,
) {
    match KeyBinding::load(keys, action, predicate, false, None, cx) {
        Ok(binding) => cx.bind_keys([binding]),
        Err(error) => log_error(&format!("binding {keys}"), &error),
    }
}
