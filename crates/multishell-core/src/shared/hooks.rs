//! OpenCode's plugin, which the helper writes; the other agents' hooks are the
//! daemon's `agent_hooks`. See Docs/design/agents/opencode-plugin.md.

pub mod opencode_plugin;

use std::io;
use std::path::Path;

use crate::file_write::write_atomically_creating_directory;
use crate::on_disk::link_target;

/// Writes an agent's hook file whole or not at all, through a link at its
/// end, so a dotfiles repo keeps the file.
pub fn write_hook_file(path: &Path, contents: &str) -> io::Result<()> {
    write_atomically_creating_directory(&link_target(path), contents.as_bytes())
}
