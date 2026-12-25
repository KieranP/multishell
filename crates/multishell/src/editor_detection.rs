//! Which catalogue editors this machine has: an application by its bundle id
//! where the platform knows one, else by its command on the login PATH.

use gpui::{App, Global};
use multishell_core::integrations::editors::EDITORS;
use multishell_daemon::Client;

use crate::app::log_error;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct EditorDetection {
    found: Vec<FoundEditor>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FoundEditor {
    id: &'static str,
    /// Found by its bundle id, else by its command alone.
    pub(crate) has_application: bool,
    pub(crate) has_command: bool,
}

impl EditorDetection {
    /// `on_path` holds the ids the login PATH has a command for.
    pub(crate) fn new(on_path: &[String], has_application: impl Fn(&str) -> bool) -> Self {
        let found = EDITORS
            .iter()
            .map(|editor| FoundEditor {
                id: editor.id,
                has_application: editor.bundle_identifier.is_some_and(&has_application),
                has_command: on_path.iter().any(|id| id == editor.id),
            })
            .filter(|it| it.has_application || it.has_command)
            .collect();
        EditorDetection { found }
    }

    pub(crate) fn found(&self, id: &str) -> Option<FoundEditor> {
        self.found.iter().find(|it| it.id == id).copied()
    }

    pub(crate) fn is_installed(&self, id: &str) -> bool {
        self.found(id).is_some()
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
            .filter(|bundle| multishell_platform::has_application(bundle))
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
pub(crate) fn set_known_editors_for_test(detection: EditorDetection, cx: &mut App) {
    cx.set_global(KnownEditors(detection));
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

        let found: Vec<(&str, bool)> = detection
            .found
            .iter()
            .map(|it| (it.id, it.has_application))
            .collect();
        assert_eq!(found, [("vscode", false), ("zed", true), ("nvim", false)]);
        assert!(detection.is_installed("zed"));
        assert!(!detection.is_installed("cursor"));
    }

    #[test]
    fn nothing_found_before_detection_answers() {
        assert!(!EditorDetection::default().is_installed("vscode"));
    }
}
