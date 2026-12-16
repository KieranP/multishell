//! Multishell: terminals, agents and git worktrees in one window.
//!
//! Each module is a feature; Docs/develop/rust-port.md says how they divide.

mod agent_launch;
mod agents;
mod alert_words;
mod alerts;
mod app;
mod appearance;
mod clipboard;
mod components;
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
mod git_state;
mod handoff;
mod helper_hand_over;
mod hosts;
mod icons;
mod local_time;
mod menus;
mod metrics;
mod notifications;
mod panel_widths;
mod path_fit;
mod platform;
mod presentations;
mod project_actions;
mod project_glyphs;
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
mod text_width;
mod theme;
mod window_frame;
mod window_keybinds;
mod window_requests;
mod words;
mod workspace;
mod workspace_state;
mod worktrees;

pub use app::run;
