//! A Finder alias: a plain file that Launch Services follows to what it names, an app included.

use std::path::Path;

const BOOKMARK_START: &[u8] = b"book\0\0\0\0mark";

pub(super) fn is_finder_alias(file: &Path, start: &[u8]) -> bool {
    start.starts_with(BOOKMARK_START) || is_flagged_as_alias(file)
}

/// Finder's own mark, which macOS goes by whatever the file holds.
#[cfg(target_os = "macos")]
fn is_flagged_as_alias(file: &Path) -> bool {
    const FINDER_INFO: &str = "com.apple.FinderInfo";
    const FINDER_INFO_LENGTH: usize = 32;
    const FLAGS_BYTE: usize = 8;
    const IS_ALIAS: u8 = 0x80;
    let mut info = [0; FINDER_INFO_LENGTH];
    let read = rustix::fs::getxattr(file, FINDER_INFO, &mut info[..]);
    read.is_ok() && info[FLAGS_BYTE] & IS_ALIAS != 0
}

#[cfg(not(target_os = "macos"))]
fn is_flagged_as_alias(_: &Path) -> bool {
    false
}
