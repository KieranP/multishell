//! The keys a menu command or a project's action is pressed with, and the
//! rules for which keys any may take; see Docs/design/shortcuts.md.

mod command;
mod key_combination;
mod overrides;
mod refusal;
mod reserved;

pub use command::ShortcutCommand;
pub use key_combination::{KeyCombination, ShortcutKey, ShortcutModifiers};
pub use overrides::{ShortcutOverride, ShortcutOverrides};
pub use refusal::ShortcutRefusal;
pub use reserved::ReservedShortcut;
