//! The editors people install, as a static table. Ids are strings in the
//! workspace so a newer build's editor loads harmlessly on an older one.

mod custom_command;

pub use custom_command::custom_editor_command_line;

/// The editor choice meaning none; a saved `None` means the same.
pub const NONE_ID: &str = "none";
/// A command template the user typed, with `{path}` for the worktree or the
/// clicked file.
pub const CUSTOM_ID: &str = "custom";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorKind {
    /// A desktop application, found by its macOS bundle id, else by its
    /// command line shim on the login shell's PATH.
    Application,
    /// Runs inside a terminal, so it opens as a new tab in the worktree.
    Terminal,
}

/// An editor Open in Editor can hand a worktree or a file to.
#[derive(Debug, PartialEq, Eq)]
pub struct Editor {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: EditorKind,
    /// How macOS's Launch Services finds the application.
    pub bundle_identifier: Option<&'static str>,
    /// A command on the login shell's PATH that opens a directory or file
    /// given its path: `code`, `subl`, `nvim`.
    pub executable: Option<&'static str>,
}

const fn application(
    id: &'static str,
    name: &'static str,
    bundle_identifier: &'static str,
    executable: Option<&'static str>,
) -> Editor {
    Editor {
        id,
        name,
        kind: EditorKind::Application,
        bundle_identifier: Some(bundle_identifier),
        executable,
    }
}

const fn terminal(id: &'static str, name: &'static str, executable: &'static str) -> Editor {
    Editor {
        id,
        name,
        kind: EditorKind::Terminal,
        bundle_identifier: None,
        executable: Some(executable),
    }
}

/// In the order the editor pop-up lists them.
pub const EDITORS: [Editor; 21] = [
    application(
        "vscode",
        "Visual Studio Code",
        "com.microsoft.VSCode",
        Some("code"),
    ),
    application(
        "cursor",
        "Cursor",
        "com.todesktop.230313mzl4w4u92",
        Some("cursor"),
    ),
    application("zed", "Zed", "dev.zed.Zed", Some("zed")),
    application("zed-preview", "Zed Preview", "dev.zed.Zed-Preview", None),
    application("sublime", "Sublime Text", "com.sublimetext.4", Some("subl")),
    application("xcode", "Xcode", "com.apple.dt.Xcode", None),
    application("nova", "Nova", "com.panic.Nova", Some("nova")),
    application("bbedit", "BBEdit", "com.barebones.bbedit", Some("bbedit")),
    application(
        "intellij",
        "IntelliJ IDEA",
        "com.jetbrains.intellij",
        Some("idea"),
    ),
    application(
        "webstorm",
        "WebStorm",
        "com.jetbrains.WebStorm",
        Some("webstorm"),
    ),
    application(
        "pycharm",
        "PyCharm",
        "com.jetbrains.pycharm",
        Some("pycharm"),
    ),
    application("goland", "GoLand", "com.jetbrains.goland", Some("goland")),
    application(
        "rubymine",
        "RubyMine",
        "com.jetbrains.rubymine",
        Some("rubymine"),
    ),
    application("clion", "CLion", "com.jetbrains.CLion", Some("clion")),
    application(
        "phpstorm",
        "PhpStorm",
        "com.jetbrains.PhpStorm",
        Some("phpstorm"),
    ),
    application("rider", "Rider", "com.jetbrains.rider", Some("rider")),
    application(
        "android-studio",
        "Android Studio",
        "com.google.android.studio",
        Some("studio"),
    ),
    terminal("nvim", "Neovim", "nvim"),
    terminal("vim", "Vim", "vim"),
    terminal("emacs", "Emacs", "emacs"),
    terminal("helix", "Helix", "hx"),
];

pub fn editor(id: &str) -> Option<&'static Editor> {
    EDITORS.iter().find(|editor| editor.id == id)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn an_application_editor_has_a_bundle_and_a_terminal_one_is_marked_so() {
        assert_eq!(
            editor("vscode").and_then(|it| it.bundle_identifier),
            Some("com.microsoft.VSCode")
        );
        assert_eq!(editor("nvim").map(|it| it.kind), Some(EditorKind::Terminal));
        assert_eq!(editor("future-editor"), None);
    }

    #[test]
    fn no_two_editors_share_an_id_and_none_takes_a_reserved_one() {
        let ids: HashSet<&str> = EDITORS.iter().map(|it| it.id).collect();
        assert_eq!(ids.len(), EDITORS.len());
        assert!(!ids.contains(NONE_ID) && !ids.contains(CUSTOM_ID));
    }

    #[test]
    fn every_editor_has_a_way_to_be_found() {
        for editor in &EDITORS {
            assert!(
                editor.bundle_identifier.is_some() || editor.executable.is_some(),
                "{}",
                editor.id
            );
        }
    }
}
