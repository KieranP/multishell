//! The quick switcher: one field to go to any agent, worktree, tab, project
//! or file, or run a menu command. See docs/design/quick-switcher/.

mod best_paths;
mod choice;
mod file_matches;
mod files;
mod folding;
mod gathering;
mod layout;
mod listing;
mod place_match;
mod query;
mod ranking;
mod recent;
mod results;
mod row_view;
mod rows;
mod scope;
mod sections;
mod switcher_view;

pub(crate) use choice::{SwitcherChoice, choose, chosen_menu_item};
pub(crate) use listing::switcher_listing;
#[cfg(test)]
pub(crate) use recent::recent_worktrees;
pub(crate) use recent::{forget_recent_worktrees_but, note_selected};
pub(crate) use rows::{PATH_STEP, SwitcherTarget};
#[cfg(test)]
pub(crate) use rows::{SwitcherRow, SwitcherRowKind};
pub(crate) use scope::SwitcherScope;
pub(crate) use switcher_view::{
    FIELD_KEY_CONTEXT, KEY_CONTEXT, QuickSwitcher, QuickSwitcherEvent, field_shortcuts, shortcuts,
};
