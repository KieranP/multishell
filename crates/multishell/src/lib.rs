//! Multishell: terminals, agents and git worktrees in one window.
//!
//! Each module is a feature; Docs/develop/rust-port.md says how they divide.

mod app;
mod workspace;

pub use app::run;
