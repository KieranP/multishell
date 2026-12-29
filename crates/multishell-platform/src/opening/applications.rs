//! The other applications on this machine, and a file opened in one by name.

use std::path::Path;
use std::process::Command;

use gpui::{App, Task};

use super::desktop_command::desktop_command;
use crate::CommandFailure;
#[cfg(feature = "test-support")]
use crate::desktop_asks::{DesktopAsk, note_desktop_ask};

/// Whether Launch Services knows an application of `bundle_identifier`.
/// A lookup only, which starts nothing.
#[cfg(target_os = "macos")]
pub fn has_application(bundle_identifier: &str) -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&objc2_foundation::NSString::from_str(
            bundle_identifier,
        ))
        .is_some()
}

/// Linux has no bundle ids, so an editor there is found by its command alone.
#[cfg(not(target_os = "macos"))]
pub fn has_application(_bundle_identifier: &str) -> bool {
    false
}

/// Opens `target` in the application of `bundle_identifier`. A test only
/// records it.
pub fn open_in_application(
    bundle_identifier: &'static str,
    target: &Path,
    cx: &mut App,
) -> Task<Result<(), CommandFailure>> {
    #[cfg(feature = "test-support")]
    {
        let target = target.to_path_buf();
        note_desktop_ask(DesktopAsk::OpenInApplication(bundle_identifier, target), cx);
        Task::ready(Ok(()))
    }
    #[cfg(not(feature = "test-support"))]
    {
        let mut command = open_in_application_command(bundle_identifier, target);
        cx.background_executor()
            .spawn(async move { super::run_opener(&mut command).map(drop) })
    }
}

/// `open` hands the file over and ends at once. Linux never finds an editor by
/// its bundle id, so it runs the editor's own command instead.
pub(super) fn open_in_application_command(bundle_identifier: &str, target: &Path) -> Command {
    let mut open = desktop_command("/usr/bin/open");
    open.args(["-b", bundle_identifier]).arg(target);
    open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_application_is_named_by_its_bundle_id_and_its_target_is_one_argument() {
        let command = open_in_application_command("dev.zed.Zed", Path::new("/a b/$x"));
        let arguments: Vec<_> = command.get_args().collect();
        assert_eq!(command.get_program(), "/usr/bin/open");
        assert_eq!(arguments, ["-b", "dev.zed.Zed", "/a b/$x"]);
    }
}
