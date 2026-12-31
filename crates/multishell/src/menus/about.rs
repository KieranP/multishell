//! Multishell > About: the version and the commit the build was made from, so
//! a bug report says which tree was run.

use gpui::{App, Window};
use multishell_platform::show_about_panel;

use crate::app_identity::APP_NAME;
use crate::dialogs::alert_words::AlertWords;
use crate::dialogs::alerts::tell;
use crate::words::t;

/// A bundle's own, the one in its Info.plist, else the crate's.
const VERSION: &str = match option_env!("MULTISHELL_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
/// From the bundle's build or build.rs; `None` in a build made without git.
const COMMIT: Option<&str> = option_env!("MULTISHELL_COMMIT");

/// The Mac's own panel where there is one, else an alert of the same words.
pub(super) fn show(window: &mut Window, cx: &mut App) {
    if show_about_panel() {
        return;
    }
    let words = AlertWords::new(APP_NAME.to_owned(), text(VERSION, COMMIT));
    drop(tell(&words, window, cx));
}

fn text(version: &str, commit: Option<&str>) -> String {
    let version = match commit {
        Some(commit) => t!(
            "about-version-and-commit",
            version = version,
            commit = commit
        ),
        None => t!("about-version", version = version),
    };
    let licence = t!("about-licence");
    format!("{version}\n{licence}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_commit_stands_beside_the_version_where_the_build_knew_it() {
        assert_eq!(
            text("1.2.0", Some("a1b2c3d")),
            "Version 1.2.0 (a1b2c3d)\nLicensed under the GNU AGPL v3."
        );
        assert_eq!(
            text("1.2.0", None),
            "Version 1.2.0\nLicensed under the GNU AGPL v3."
        );
    }
}
