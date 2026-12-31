//! What this build calls itself, to the user and to the desktop.

pub(crate) const APP_NAME: &str = "Multishell";
/// The window's app id on Linux, which names the desktop entry make-app.sh writes.
pub(crate) const APP_ID: &str = match option_env!("MULTISHELL_LINUX_APP_ID") {
    Some(id) => id,
    None if cfg!(debug_assertions) => "multishell.debug",
    None => "multishell",
};
