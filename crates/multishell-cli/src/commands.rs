//! The commands that drive the app: each a request, or a few, over its socket.

mod actions;
mod app;
mod board;
mod config;
mod debug;
mod files;
mod panes;
mod pr;
mod projects;
mod review;
mod sidebar;
mod tabs;
mod ui;
mod window;
mod worktrees;

use crate::Environment;
use crate::usage_error::{Outcome, UsageError};

pub(crate) const ACTIONS: &str = "actions";
pub(crate) const BOARD: &str = "board";
pub(crate) const INFO: &str = "info";
pub(crate) const OPEN: &str = "open";
pub(crate) const QUIT: &str = "quit";
pub(crate) const CONFIG: &str = "config";
pub(crate) const DEBUG: &str = "debug";
pub(crate) const FILES: &str = "files";
pub(crate) const PANES: &str = "panes";
pub(crate) const PR: &str = "pr";
pub(crate) const PROJECTS: &str = "projects";
pub(crate) const REVIEW: &str = "review";
pub(crate) const SIDEBAR: &str = "sidebar";
pub(crate) const TABS: &str = "tabs";
pub(crate) const UI: &str = "ui";
pub(crate) const WINDOW: &str = "window";
pub(crate) const WORKTREES: &str = "worktrees";

/// The Swift helper's other commands, which land with the views and agents they drive.
const LATER_COMMANDS: [&str; 1] = ["ci"];

/// `None` for a word that names no command driving the app.
pub(crate) fn run_control(arguments: &[String], environment: &Environment) -> Option<Outcome> {
    let (word, rest) = arguments.split_first()?;
    let outcome = match word.as_str() {
        ACTIONS => actions::run_actions(rest, environment),
        BOARD => board::run_board(rest, environment),
        INFO => app::run_info(rest, environment),
        OPEN => app::run_open(rest, environment),
        QUIT => app::run_quit(rest, environment),
        CONFIG => config::run_config(rest, environment),
        DEBUG => debug::run_debug(rest, environment),
        FILES => files::run_files(rest, environment),
        PANES => panes::run_panes(rest, environment),
        PR => pr::run_pr(rest, environment),
        PROJECTS => projects::run_projects(rest, environment),
        REVIEW => review::run_review(rest, environment),
        SIDEBAR => sidebar::run_sidebar(rest, environment),
        TABS => tabs::run_tabs(rest, environment),
        UI => ui::run_ui(rest, environment),
        WINDOW => window::run_window(rest, environment),
        WORKTREES => worktrees::run_worktrees(rest, environment),
        later if LATER_COMMANDS.contains(&later) => Err(not_in_this_build(later).into()),
        _ => return None,
    };
    Some(outcome)
}

/// A usage error, as a typo is, so a script sees exit 2 either way.
pub(crate) fn not_in_this_build(words: &str) -> UsageError {
    UsageError::without_topic(format!("{words} is not in this build of Multishell yet"))
}
