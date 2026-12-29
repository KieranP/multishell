//! The keys a menu command or a project's action is pressed with, and the
//! rules for which keys any may take; see docs/design/shortcuts.md.

mod command;
mod judging;
mod key_combination;
mod overrides;
mod platform;
mod refusal;
mod reserved;

pub use command::ShortcutCommand;
pub use judging::UnavailableKeys;
pub use key_combination::{KeyCombination, ShortcutKey, ShortcutModifiers};
pub use overrides::{ShortcutOverride, ShortcutOverrides};
pub use platform::ShortcutPlatform;
pub use refusal::ShortcutRefusal;
pub use reserved::ReservedShortcut;
