//! Text a keybind wrote to a file, in the drops directory so the same sweep
//! clears it. See docs/design/terminals/keybinds.md.

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use gpui::App;
use libghostty_vt::fmt::Format;
use multishell_daemon::drops_directory::make_directory;
use multishell_terminal::config::{WrittenFile, WrittenPart};

use crate::app::log_error;
use crate::drops_directory::DropsDirectory;

/// A screen can show a secret, so only its user reads the file.
const OWNER_ONLY: u32 = 0o600;

pub(super) fn save(text: &[u8], file: WrittenFile, cx: &App) -> Option<PathBuf> {
    let drops = &cx.try_global::<DropsDirectory>()?.0;
    save_in(drops, text, file_name(file))
        .inspect_err(|error| log_error("writing a terminal's text to a file", error))
        .ok()
}

fn save_in(drops: &Path, text: &[u8], name: &str) -> io::Result<PathBuf> {
    let path = make_directory(drops)?.join(name);
    let mut options = OpenOptions::new();
    let mut file = options
        .write(true)
        .create_new(true)
        .mode(OWNER_ONLY)
        .open(&path)?;
    file.write_all(text)?;
    Ok(path)
}

/// Ghostty's own names.
fn file_name(file: WrittenFile) -> &'static str {
    match (file.part, file.format) {
        (WrittenPart::Everything, Format::Html) => "screen.html",
        (WrittenPart::Everything, _) => "screen.txt",
        (WrittenPart::Scrollback, Format::Html) => "history.html",
        (WrittenPart::Scrollback, _) => "history.txt",
        (WrittenPart::Selection, Format::Html) => "selection.html",
        (WrittenPart::Selection, _) => "selection.txt",
    }
}
