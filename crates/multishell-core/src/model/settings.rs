//! The user's choices as the state file keeps them: app-wide ones, a
//! project's overrides, and the keys of its commands and actions. See
//! Docs/design/settings.md; every key and written word here is in users'
//! state files, so a rename keeps the persisted one.

mod appearance;
mod choices;
mod notifications;
mod project;
mod shortcuts;
mod worktree;

pub use appearance::{Appearance, DEFAULT_THEME_ID, DEFAULT_UI_FONT_SIZE};
pub use choices::{
    ChangeScope, DiffAlgorithm, FileTabLayout, FileTabRendering, GitStatusIndicator,
    ServiceIntegration, WorktreeSortOrder,
};
pub use notifications::NotificationPreference;
pub use project::{
    ANSI_SLOT_COUNT, ActionShortcuts, ProjectAction, ProjectSettings, TrustDecision,
};
pub use shortcuts::{
    KeyCombination, ReservedShortcut, ShortcutCommand, ShortcutKey, ShortcutModifiers,
    ShortcutOverride, ShortcutOverrides, ShortcutRefusal,
};
pub use worktree::WorktreeSettings;

use serde::{Deserialize, Deserializer};

/// Absent or `null` reads as the default and a wrong type fails, as the
/// Swift build's `decodeIfPresent ?? default` read every such field.
pub(crate) fn present_or_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}
