//! Which catalogue editors this machine has: an application by its bundle id
//! where the platform knows one, else by its command on the login PATH.

use gpui::{App, Global};
use multishell_core::shared::editors::EDITORS;
use multishell_daemon::Client;

use crate::app::log_error;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct EditorDetection {
    /// Catalogue ids, in catalogue order.
    installed: Vec<&'static str>,
}

impl EditorDetection {
    /// `on_path` holds the ids the login PATH has a command for.
    pub(crate) fn new(on_path: &[String], has_application: impl Fn(&str) -> bool) -> Self {
        let installed = EDITORS
            .iter()
            .filter(|editor| {
                editor.bundle_identifier.is_some_and(&has_application)
                    || on_path.iter().any(|id| id == editor.id)
            })
            .map(|editor| editor.id)
            .collect();
        EditorDetection { installed }
    }

    pub(crate) fn is_installed(&self, id: &str) -> bool {
        self.installed.contains(&id)
    }
}

/// Empty until the first detection answers.
#[derive(Default)]
struct KnownEditors(EditorDetection);

impl Global for KnownEditors {}

/// Looks every application up off the main thread, as Launch Services may
/// wait on disk, and asks this machine's daemon for the commands.
pub(crate) fn find_editors(local: &Client, cx: &mut App) {
    let commands = local.find_editors();
    let applications = cx.background_executor().spawn(async {
        EDITORS
            .iter()
            .filter_map(|editor| editor.bundle_identifier)
            .filter(|bundle| crate::platform::has_application(bundle))
            .collect::<Vec<&'static str>>()
    });
    cx.spawn(async move |cx| {
        let on_path = commands.await.unwrap_or_else(|error| {
            log_error("finding the editors on the login PATH", &error);
            Vec::new()
        });
        let applications = applications.await;
        let detection = EditorDetection::new(&on_path, |bundle| applications.contains(&bundle));
        cx.update(|cx| {
            cx.set_global(KnownEditors(detection));
            cx.refresh_windows();
        });
    })
    .detach();
}

pub(crate) fn known_editors(cx: &App) -> EditorDetection {
    cx.try_global::<KnownEditors>()
        .map(|known| known.0.clone())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editors_are_found_by_bundle_id_or_command_and_terminal_ones_by_command_only() {
        let on_path = ["vscode".to_owned(), "nvim".to_owned()];
        let detection = EditorDetection::new(&on_path, |bundle| {
            ["dev.zed.Zed", "com.example.unknown"].contains(&bundle)
        });

        assert_eq!(detection.installed, ["vscode", "zed", "nvim"]);
        assert!(detection.is_installed("zed"));
        assert!(!detection.is_installed("cursor"));
    }

    #[test]
    fn nothing_found_before_detection_answers() {
        assert!(!EditorDetection::default().is_installed("vscode"));
    }
}
