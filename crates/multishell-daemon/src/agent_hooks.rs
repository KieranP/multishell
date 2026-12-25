//! Each agent's hooks, which run the helper on the host the agent runs on: what a hook's payload
//! says, and writing the hooks into the agent's file. See docs/design/agents/reports-and-hooks.md.

mod catalogue;
mod event;
mod helper_link;
mod hook_file;
mod hook_line;
mod hook_processes;
mod host_hooks;
mod installation;
mod integration;
mod json;
mod opencode_plugin;
mod own_files;
mod payload;
mod reports;

#[cfg(test)]
mod fixtures;

pub use catalogue::{integration, integrations};
pub use helper_link::helper_reference;
pub(crate) use helper_link::{folder_on_path, link_beside_socket, point_beside_socket};
pub use hook_file::HookFileError;
pub use hook_line::{RETIRED_SUBCOMMAND, SUBCOMMAND};
pub use hook_processes::reporting_pid;
pub use host_hooks::{AgentHookChange, AgentHookFile, AgentHookRefusal};
pub(crate) use host_hooks::{change_hooks, hook_files};
pub use installation::InstallState;
pub use integration::AgentHookIntegration;
pub use payload::AgentHookPayload;
pub use reports::HookContext;

/// The shells under `pid` whose arguments hold `marker`, `None` for none.
pub fn background_shells(pid: i32, marker: &str) -> Option<Vec<i32>> {
    let shells = hook_processes::children_whose_arguments_contain(pid, marker);
    (!shells.is_empty()).then_some(shells)
}
