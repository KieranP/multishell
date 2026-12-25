//! The editors people install, as a static table. Ids are strings in the
//! workspace so a newer build's editor loads harmlessly on an older one.

mod custom_command;
mod file_place;

pub use custom_command::custom_editor_command_line;
pub use file_place::{EditorWords, FilePlace, PlaceSyntax, editor_words};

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
    /// How its command takes a line, `None` for one known to take none.
    pub place_syntax: Option<PlaceSyntax>,
}

impl Editor {
    const fn taking_a_place(self, syntax: PlaceSyntax) -> Editor {
        Editor {
            place_syntax: Some(syntax),
            ..self
        }
    }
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
        place_syntax: None,
    }
}

const fn terminal(id: &'static str, name: &'static str, executable: &'static str) -> Editor {
    Editor {
        id,
        name,
        kind: EditorKind::Terminal,
        bundle_identifier: None,
        executable: Some(executable),
        place_syntax: None,
    }
}

/// In the order the editor pop-up lists them.
pub const EDITORS: [Editor; 21] = [
    application(
        "vscode",
        "Visual Studio Code",
        "com.microsoft.VSCode",
        Some("code"),
    )
    .taking_a_place(PlaceSyntax::GotoOption),
    application(
        "cursor",
        "Cursor",
        "com.todesktop.230313mzl4w4u92",
        Some("cursor"),
    )
    .taking_a_place(PlaceSyntax::GotoOption),
    application("zed", "Zed", "dev.zed.Zed", Some("zed")).taking_a_place(PlaceSyntax::AfterPath),
    application("zed-preview", "Zed Preview", "dev.zed.Zed-Preview", None),
    application("sublime", "Sublime Text", "com.sublimetext.4", Some("subl"))
        .taking_a_place(PlaceSyntax::AfterPath),
    application("xcode", "Xcode", "com.apple.dt.Xcode", None),
    application("nova", "Nova", "com.panic.Nova", Some("nova")),
    application("bbedit", "BBEdit", "com.barebones.bbedit", Some("bbedit"))
        .taking_a_place(PlaceSyntax::PlusLine),
    application(
        "intellij",
        "IntelliJ IDEA",
        "com.jetbrains.intellij",
        Some("idea"),
    )
    .taking_a_place(PlaceSyntax::LineOptions),
    application(
        "webstorm",
        "WebStorm",
        "com.jetbrains.WebStorm",
        Some("webstorm"),
    )
    .taking_a_place(PlaceSyntax::LineOptions),
    application(
        "pycharm",
        "PyCharm",
        "com.jetbrains.pycharm",
        Some("pycharm"),
    )
    .taking_a_place(PlaceSyntax::LineOptions),
    application("goland", "GoLand", "com.jetbrains.goland", Some("goland"))
        .taking_a_place(PlaceSyntax::LineOptions),
    application(
        "rubymine",
        "RubyMine",
        "com.jetbrains.rubymine",
        Some("rubymine"),
    )
    .taking_a_place(PlaceSyntax::LineOptions),
    application("clion", "CLion", "com.jetbrains.CLion", Some("clion"))
        .taking_a_place(PlaceSyntax::LineOptions),
    application(
        "phpstorm",
        "PhpStorm",
        "com.jetbrains.PhpStorm",
        Some("phpstorm"),
    )
    .taking_a_place(PlaceSyntax::LineOptions),
    application("rider", "Rider", "com.jetbrains.rider", Some("rider"))
        .taking_a_place(PlaceSyntax::LineOptions),
    application(
        "android-studio",
        "Android Studio",
        "com.google.android.studio",
        Some("studio"),
    )
    .taking_a_place(PlaceSyntax::LineOptions),
    terminal("nvim", "Neovim", "nvim").taking_a_place(PlaceSyntax::PlusCursorCall),
    terminal("vim", "Vim", "vim").taking_a_place(PlaceSyntax::PlusCursorCall),
    terminal("emacs", "Emacs", "emacs").taking_a_place(PlaceSyntax::PlusLineAndColumn),
    terminal("helix", "Helix", "hx").taking_a_place(PlaceSyntax::AfterPath),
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
