//! The application the system opens plain text in. Never the file's own type's
//! handler, which can run it; see Docs/design/terminals/links.md.

use std::path::Path;
use std::process::Command;

use gpui::{App, Task};

#[cfg(all(not(test), not(target_os = "macos")))]
use crate::words::t;

/// Opens `target` as text, answering with the system's words where it cannot.
/// A test only records it.
pub(crate) fn open_in_text_editor(target: &Path, cx: &mut App) -> Task<Result<(), String>> {
    #[cfg(test)]
    {
        cx.default_global::<TextEditorOpens>()
            .0
            .push(target.to_path_buf());
        Task::ready(Ok(()))
    }
    #[cfg(not(test))]
    {
        let target = target.to_path_buf();
        cx.background_executor().spawn(async move {
            #[cfg(target_os = "macos")]
            let mut command = open_as_text_command(&target);
            #[cfg(not(target_os = "macos"))]
            let mut command = desktop_entry_command(&plain_text_entry()?, &target);
            super::run_opener(&mut command).map(drop)
        })
    }
}

/// `-t` is the application set for plain text, whatever `target` is.
#[cfg(any(target_os = "macos", test))]
fn open_as_text_command(target: &Path) -> Command {
    let mut open = Command::new("/usr/bin/open");
    open.arg("-t").arg(target);
    open
}

/// The desktop entry set for plain text, such as `org.gnome.TextEditor.desktop`.
#[cfg(all(not(test), not(target_os = "macos")))]
fn plain_text_entry() -> Result<String, String> {
    let mut query = Command::new("xdg-mime");
    query.args(["query", "default", "text/plain"]);
    let entry = super::run_opener(&mut query)?.trim().to_owned();
    if entry.is_empty() {
        return Err(t!("error-no-text-editor"));
    }
    Ok(entry)
}

#[cfg(any(not(target_os = "macos"), test))]
fn desktop_entry_command(entry: &str, target: &Path) -> Command {
    let mut launch = Command::new("gtk-launch");
    launch.arg(entry).arg(target);
    launch
}

#[cfg(test)]
#[derive(Default)]
struct TextEditorOpens(Vec<std::path::PathBuf>);

#[cfg(test)]
impl gpui::Global for TextEditorOpens {}

#[cfg(test)]
pub(crate) fn text_editor_opens_for_test(cx: &App) -> Vec<std::path::PathBuf> {
    cx.try_global::<TextEditorOpens>()
        .map(|opens| opens.0.clone())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(command: &Command) -> Vec<&str> {
        std::iter::once(command.get_program())
            .chain(command.get_args())
            .map(|word| word.to_str().unwrap())
            .collect()
    }

    #[test]
    fn a_script_is_opened_by_the_application_for_plain_text_and_not_its_own() {
        let script = Path::new("/a b/run.command");
        assert_eq!(
            words(&open_as_text_command(script)),
            ["/usr/bin/open", "-t", "/a b/run.command"]
        );
        assert_eq!(
            words(&desktop_entry_command("gedit.desktop", script)),
            ["gtk-launch", "gedit.desktop", "/a b/run.command"]
        );
    }
}
