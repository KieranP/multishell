//! The user's choices as the state file keeps them, app-wide and per project; see
//! Docs/design/settings.md. Every key and word here is persisted, so a rename keeps it.

mod appearance;
mod choices;
mod notifications;
mod project;
mod shared_project_settings;
mod shortcuts;
mod worktree;

pub use appearance::{Appearance, DEFAULT_THEME_ID, DEFAULT_UI_FONT_SIZE};
pub use choices::{
    ChangeScope, DiffAlgorithm, FileTabLayout, FileTabRendering, GitStatusIndicator,
    ServiceIntegration, WorktreeSortOrder,
};
pub use notifications::NotificationPreference;
pub use project::{
    ANSI_SLOT_COUNT, ActionShortcuts, ActionTabChange, FileActions, ProjectAction, ProjectSettings,
    RenamedAction, TrustDecision,
};
pub use shared_project_settings::{
    ConfinedPaths, SharedProjectSettings, SharedSettingsExport, TrustCovered, TrustCoveredField,
    TrustCoveredStart,
};
pub use shortcuts::{
    KeyCombination, ReservedShortcut, ShortcutCommand, ShortcutKey, ShortcutModifiers,
    ShortcutOverride, ShortcutOverrides, ShortcutPlatform, ShortcutRefusal,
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
