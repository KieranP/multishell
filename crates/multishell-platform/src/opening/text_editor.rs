//! The application the system opens plain text in. Never the file's own type's
//! handler, which can run it; see docs/design/terminals/links.md.

use std::path::Path;
#[cfg(any(target_os = "macos", test))]
use std::process::Command;

use gpui::{App, Task};

use super::OpenFailure;
#[cfg(any(target_os = "macos", test))]
use super::desktop_command::desktop_command;
#[cfg(all(target_os = "linux", not(feature = "test-support")))]
use super::desktop_entry::{default_entry, open_in_entry};
#[cfg(feature = "test-support")]
use crate::desktop_asks::{DesktopAsk, note_desktop_ask};

/// Opens `target` as text. A test only records it.
pub fn open_in_text_editor(target: &Path, cx: &mut App) -> Task<Result<(), OpenFailure>> {
    #[cfg(feature = "test-support")]
    {
        note_desktop_ask(DesktopAsk::OpenAsText(target.to_path_buf()), cx);
        Task::ready(Ok(()))
    }
    #[cfg(not(feature = "test-support"))]
    {
        let target = target.to_path_buf();
        cx.background_executor()
            .spawn(async move { open_as_text(&target) })
    }
}

#[cfg(all(target_os = "macos", not(feature = "test-support")))]
fn open_as_text(target: &Path) -> Result<(), OpenFailure> {
    super::run_opener(&mut open_as_text_command(target))?;
    Ok(())
}

#[cfg(all(target_os = "linux", not(feature = "test-support")))]
fn open_as_text(target: &Path) -> Result<(), OpenFailure> {
    let entry = default_entry("text/plain")?.ok_or(OpenFailure::NoApplication)?;
    Ok(open_in_entry(&entry, target)?)
}

/// `-t` is the application set for plain text, whatever `target` is.
#[cfg(any(target_os = "macos", test))]
pub(super) fn open_as_text_command(target: &Path) -> Command {
    let mut open = desktop_command("/usr/bin/open");
    open.arg("-t").arg(target);
    open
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
    }
}
