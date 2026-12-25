//! Multishell: terminals, agents and git worktrees in one window. Each module is a feature;
//! docs/develop/app-architecture.md says how they fit together.
#![forbid(unsafe_code)]

mod abbreviated_path;
mod agent_launch;
mod agents;
mod alert_words;
mod alerts;
mod app;
mod ask_failure;
#[cfg(test)]
mod clicks_for_test;
mod debug_info;
mod debug_tools;
mod detail_cover;
mod drops_directory;
mod editor_detection;
mod editor_launch;
mod file_actions;
mod files;
mod files_panel;
mod find;
mod finder_order;
mod git_state;
mod handoff;
mod helper_hand_over;
mod hidden_characters;
mod hosts;
mod local_time;
mod menus;
mod notifications;
mod owed_save;
mod panel_widths;
mod presentations;
mod project_actions;
mod projects;
mod prompts;
mod questions;
mod quick_switcher;
mod quitting;
mod review_comments;
#[cfg(test)]
mod scratch_project;
mod screenshot;
mod services;
mod settings;
mod shared_settings;
mod side_columns;
mod sidebar;
mod spoken;
mod tabs;
mod terminal;
mod themes;
mod time_order;
#[cfg(test)]
mod two_families_for_test;
mod unlisted;
mod window_frame;
mod window_keybinds;
mod window_requests;
mod words;
mod workspace;
mod workspace_state;
mod worktrees;

pub use app::run;
