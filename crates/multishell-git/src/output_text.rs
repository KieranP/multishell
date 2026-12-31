//! git's output as lines, paths, records and counts.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

pub(crate) fn lines(output: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(output)
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(crate) fn first_line(output: &[u8]) -> Option<String> {
    String::from_utf8_lossy(output)
        .lines()
        .find(|line| !line.is_empty())
        .map(str::to_owned)
}

/// Paths git printed one to a line, each byte kept: Linux names need not be UTF-8.
pub(crate) fn path_lines(output: &[u8]) -> Vec<PathBuf> {
    output
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| PathBuf::from(OsStr::from_bytes(line)))
        .collect()
}

pub(crate) fn first_path(output: &[u8]) -> Option<PathBuf> {
    output
        .split(|byte| *byte == b'\n')
        .find(|line| !line.is_empty())
        .map(|line| PathBuf::from(OsStr::from_bytes(line)))
}

/// A count git printed alone on its line, as `rev-list --count` does.
pub(crate) fn count_in(output: &[u8]) -> Option<usize> {
    std::str::from_utf8(output).ok()?.trim().parse().ok()
}

/// What a command given `-z` printed, each record's NUL off and no empty one.
pub(crate) fn nul_records(output: &[u8]) -> impl Iterator<Item = &[u8]> {
    output.split(|byte| *byte == 0).filter(|it| !it.is_empty())
}

/// As `nul_records`, each record a path, its bytes kept.
pub(crate) fn nul_paths(output: &[u8]) -> impl Iterator<Item = &Path> {
    nul_records(output).map(|it| Path::new(OsStr::from_bytes(it)))
}

/// A record of `ls-files -s`: its fields, and its path, which may hold more tabs.
pub(crate) fn split_at_tab(record: &[u8]) -> Option<(&[u8], &[u8])> {
    let mut parts = record.splitn(2, |byte| *byte == b'\t');
    Some((parts.next()?, parts.next()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_git_printed_keeps_bytes_that_are_not_utf8() {
        let paths = path_lines(b"/srv/caf\xe9/.git\n/srv/caf\xe9\n");
        let bytes: Vec<&[u8]> = paths.iter().map(|it| it.as_os_str().as_bytes()).collect();
        assert_eq!(bytes, [&b"/srv/caf\xe9/.git"[..], b"/srv/caf\xe9"]);
    }
}
