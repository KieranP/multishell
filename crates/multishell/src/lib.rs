//! Multishell: terminals, agents and git worktrees in one window. Each module is a feature;
//! docs/develop/app-architecture.md says how they fit together.
#![forbid(unsafe_code)]
#![cfg_attr(
    test,
    allow(
        clippy::let_underscore_must_use,
        clippy::string_slice,
        reason = "a panic is how a test fails, and what it leaves behind goes with its folder"
    )
)]
#![cfg_attr(
    all(test, target_os = "macos"),
    allow(
        linker_messages,
        reason = "ld says on each build that the tests' unwind table is over 16 MB, which only slows a panic"
    )
)]

mod abbreviated_path;
mod account_folders;
mod agent_launch;
mod agents;
mod app;
mod app_identity;
mod debug_info;
mod debug_tools;
mod detail_cover;
mod dialogs;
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
mod json_record;
mod key_bindings;
mod local_time;
mod menus;
mod notifications;
mod owed_save;
mod project_actions;
mod projects;
mod quick_switcher;
mod quitting;
mod review_comments;
mod run_request;
mod screenshot;
mod services;
mod session_state_dot;
mod settings;
mod shared_settings;
mod sidebar;
mod spare_buffers;
mod spoken;
mod tabs;
mod terminal;
#[cfg(test)]
mod test_support;
mod themes;
mod time_order;
mod unlisted;
mod window_frame;
mod window_keybinds;
mod window_requests;
mod words;
mod workspace;
mod workspace_state;
mod worktrees;

pub use app::run;
