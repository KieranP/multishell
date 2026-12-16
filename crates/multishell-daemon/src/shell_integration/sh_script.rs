//! A script of ours or the user's read by /bin/sh through the login shell, as
//! a hook and an action are; see Docs/design/hooks.md.

use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;

use multishell_core::integrations::shells::any_shell_quoted;

pub(crate) const SCRIPT_VARIABLE: &str = "MULTISHELL_SCRIPT";
/// The script rides a variable so no shell's quoting reaches it.
pub(crate) const EVAL_SCRIPT_COMMAND: &str = "exec /bin/sh -c '_multishell_script=$MULTISHELL_SCRIPT; \
     unset MULTISHELL_SCRIPT; eval \"$_multishell_script\"'";

/// A directory as /bin/sh is told it.
pub(crate) struct DirectoryInSh {
    /// Run before `word` is read; blank for a name that is text.
    pub(crate) setup: String,
    pub(crate) word: String,
}

impl DirectoryInSh {
    /// A name that is not UTF-8 goes as its bytes through printf, its `x` keeping
    /// a trailing newline that `$(…)` would strip.
    pub(crate) fn of(directory: &Path) -> DirectoryInSh {
        if let Some(text) = directory.to_str() {
            return DirectoryInSh {
                setup: String::new(),
                word: any_shell_quoted(text),
            };
        }
        let octal: String = directory
            .as_os_str()
            .as_bytes()
            .iter()
            .map(|byte| format!("\\{byte:03o}"))
            .collect();
        DirectoryInSh {
            setup: format!("_multishell_directory=$(printf '{octal}x')\n"),
            word: "\"${_multishell_directory%x}\"".to_owned(),
        }
    }
}
