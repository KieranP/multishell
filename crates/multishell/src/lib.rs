//! Multishell: terminals, agents and git worktrees in one window.
//!
//! Each module is a feature; Docs/develop/rust-port.md says how they divide.

mod app;
mod appearance;
mod components;
mod icons;
mod metrics;
mod screenshot;
mod sidebar;
mod tabs;
mod theme;
mod words;
mod workspace;

pub use app::run;
