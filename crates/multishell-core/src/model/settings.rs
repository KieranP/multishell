//! The user's choices as the state file keeps them, app-wide and per project; see
//! docs/design/settings/values-and-trust.md. Every key and word is persisted: a rename keeps it.

mod appearance;
mod choices;
mod icon_tint;
mod notifications;
mod project;
mod shared_project_settings;
mod shortcuts;
mod worktree;

pub use appearance::{
    DEFAULT_FILE_FONT_SIZE, DEFAULT_THEME_ID, DEFAULT_UI_FONT_SIZE, SavedAppearance,
};
pub use choices::{
    ChangeScope, DiffAlgorithm, FileTabLayout, FileTabRendering, GitStatusIndicator,
    ServiceIntegration, WorktreeSortOrder,
};
pub use icon_tint::ANSI_SLOT_COUNT;
pub use notifications::{NotifiableState, NotificationPreference};
pub use project::{
    ActionShortcuts, ActionTabChange, FileActions, ProjectAction, ProjectSettings, RenamedAction,
    RowSettings, TrustDecision,
};
pub use shared_project_settings::{
    ConfinedPaths, SharedProjectSettings, SharedSettingsExport, TrustCovered, TrustCoveredField,
    TrustCoveredStart,
};
pub use shortcuts::{
    KeyCombination, ReservedShortcut, ShortcutCommand, ShortcutKey, ShortcutModifiers,
    ShortcutOverride, ShortcutOverrides, ShortcutPlatform, ShortcutRefusal, UnavailableKeys,
};
pub use worktree::WorktreeSettings;
