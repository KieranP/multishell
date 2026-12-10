//! A shell's directory report read into a path. Ours sends it raw in Ghostty's
//! `kitty-shell-cwd://` form; fish and others send a percent-encoded `file://`.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

const RAW_SCHEME: &[u8] = b"kitty-shell-cwd://";
const FILE_SCHEME: &[u8] = b"file://";
const LOCALHOST: &[u8] = b"localhost";
/// macOS's `MAXHOSTNAMELEN`, which Linux's 64-byte limit fits in.
const HOST_NAME_CAPACITY: usize = 256;

/// What a report says of the session's directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ReportedDirectory {
    Path(PathBuf),
    /// An empty report, which a shell sends for a directory it cannot name,
    /// or one that names no absolute path.
    Unknown,
    /// Another machine's, as from a shell over ssh; Ghostty ignores it too.
    Elsewhere,
}

pub(super) fn reported_directory(report: &[u8]) -> ReportedDirectory {
    let path = match url_parts(report) {
        Some((host, _)) if !is_this_machine(host) => return ReportedDirectory::Elsewhere,
        Some((_, path)) => path,
        None => report.to_vec(),
    };
    if path.starts_with(b"/") {
        ReportedDirectory::Path(PathBuf::from(OsStr::from_bytes(&path)))
    } else {
        ReportedDirectory::Unknown
    }
}

/// A URL report's host and path, the path decoded where its scheme encodes it.
fn url_parts(report: &[u8]) -> Option<(&[u8], Vec<u8>)> {
    if let Some(rest) = report.strip_prefix(RAW_SCHEME) {
        let (host, path) = split_at_path(rest);
        return Some((host, path.to_vec()));
    }
    let (host, path) = split_at_path(report.strip_prefix(FILE_SCHEME)?);
    Some((host, percent_decoded(path)))
}

/// All host where there is no slash.
fn split_at_path(rest: &[u8]) -> (&[u8], &[u8]) {
    rest.split_at(
        rest.iter()
            .position(|&byte| byte == b'/')
            .unwrap_or(rest.len()),
    )
}

/// No host, `localhost` or this machine's name, as Ghostty takes one.
fn is_this_machine(host: &[u8]) -> bool {
    host.is_empty() || host == LOCALHOST || this_host_name().is_some_and(|name| name == host)
}

/// Asked each time, as a Mac renames itself on another network.
fn this_host_name() -> Option<Vec<u8>> {
    let mut buffer = [0_u8; HOST_NAME_CAPACITY];
    // SAFETY: gethostname writes at most the length given into a live buffer.
    if unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) } != 0 {
        return None;
    }
    let end = buffer.iter().position(|&byte| byte == 0)?;
    Some(buffer[..end].to_vec())
}

/// A `%` not followed by two hex digits is kept as written.
fn percent_decoded(text: &[u8]) -> Vec<u8> {
    let mut decoded = Vec::with_capacity(text.len());
    let mut index = 0;
    while index < text.len() {
        let escaped = (text[index] == b'%')
            .then(|| text.get(index + 1..index + 3))
            .flatten()
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match escaped {
            Some(byte) => {
                decoded.push(byte);
                index += 3;
            }
            None => {
                decoded.push(text[index]);
                index += 1;
            }
        }
    }
    decoded
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(report: &str) -> ReportedDirectory {
        reported_directory(report.as_bytes())
    }

    fn path(text: &str) -> ReportedDirectory {
        ReportedDirectory::Path(PathBuf::from(text))
    }

    #[test]
    fn our_raw_report_is_read_as_written_past_its_host() {
        assert_eq!(
            read("kitty-shell-cwd://localhost/Users/me/a b%20c"),
            path("/Users/me/a b%20c")
        );
        assert_eq!(read("kitty-shell-cwd:///tmp"), path("/tmp"));
    }

    #[test]
    fn a_file_url_is_percent_decoded() {
        assert_eq!(
            read("file://localhost/Users/me/a%20b/%C3%A9"),
            path("/Users/me/a b/é")
        );
        assert_eq!(read("file:///x/100%"), path("/x/100%"));
    }

    #[test]
    fn a_report_naming_this_machine_is_read() {
        let name = String::from_utf8(this_host_name().unwrap()).unwrap();
        assert_eq!(read(&format!("file://{name}/srv")), path("/srv"));
        assert_eq!(read(&format!("kitty-shell-cwd://{name}/srv")), path("/srv"));
    }

    #[test]
    fn a_report_from_another_machine_names_no_directory_here() {
        assert_eq!(
            read("file://elsewhere.invalid/home/me"),
            ReportedDirectory::Elsewhere
        );
        assert_eq!(
            read("kitty-shell-cwd://elsewhere.invalid/home/me"),
            ReportedDirectory::Elsewhere
        );
    }

    #[test]
    fn a_bare_path_is_taken_whole() {
        assert_eq!(read("/srv/app"), path("/srv/app"));
    }

    #[test]
    fn an_empty_or_relative_report_names_no_directory() {
        assert_eq!(read(""), ReportedDirectory::Unknown);
        assert_eq!(
            read("kitty-shell-cwd://localhost"),
            ReportedDirectory::Unknown
        );
        assert_eq!(read("relative/dir"), ReportedDirectory::Unknown);
    }
}
