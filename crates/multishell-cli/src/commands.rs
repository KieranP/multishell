//! The commands that drive the app: each a request, or a few, over its socket.

mod actions;
mod app;
mod board;
mod ci;
mod config;
mod debug;
mod debug_log;
mod debug_samples;
mod files;
mod following;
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
use crate::usage_error::Outcome;

pub(crate) const ACTIONS: &str = "actions";
pub(crate) const BOARD: &str = "board";
pub(crate) const CI: &str = "ci";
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

/// `None` for a word that names no command driving the app.
pub(crate) fn run_control(arguments: &[String], environment: &Environment) -> Option<Outcome> {
    let (word, rest) = arguments.split_first()?;
    let outcome = match word.as_str() {
        ACTIONS => actions::run_actions(rest, environment),
        BOARD => board::run_board(rest, environment),
        CI => ci::run_ci(rest, environment),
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
        _ => return None,
    };
    Some(outcome)
}
