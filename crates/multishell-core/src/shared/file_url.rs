//! A path saved as Foundation saved a `URL`: `file://` and the path with
//! every byte outside its path set percent-encoded, a folder ending in `/`.

use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Deserializer, Serializer};

use super::platform;

const SCHEME: &str = "file://";

/// The bytes Foundation's `urlPathAllowed` leaves bare, checked against its output.
fn is_left_bare(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!$&'()*+,-./:;=@_~".contains(&byte)
}

/// `path` as a URL string; a folder's ends in `/`.
pub fn url_text(path: &Path, is_directory: bool) -> String {
    let mut text = String::from(SCHEME);
    for &byte in path.as_os_str().as_bytes() {
        if is_left_bare(byte) {
            text.push(char::from(byte));
        } else {
            text.push_str(&format!("%{byte:02X}"));
        }
    }
    if is_directory && !text.ends_with('/') {
        text.push('/');
    }
    text
}

/// The path a `file://` URL names, `None` for any other text.
pub fn path_from_url_text(text: &str) -> Option<PathBuf> {
    let encoded = text
        .strip_prefix(SCHEME)
        .map(|rest| rest.strip_prefix("localhost").unwrap_or(rest))?;
    if !encoded.starts_with('/') {
        return None;
    }
    let mut bytes = Vec::with_capacity(encoded.len());
    let mut rest = encoded.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        let hex = after.get(..2).and_then(|it| std::str::from_utf8(it).ok());
        match (byte, hex.and_then(|it| u8::from_str_radix(it, 16).ok())) {
            (b'%', Some(decoded)) => {
                bytes.push(decoded);
                rest = &after[2..];
            }
            _ => {
                bytes.push(byte);
                rest = after;
            }
        }
    }
    let path = PathBuf::from(OsString::from_vec(bytes));
    Some(normalized(&path))
}

/// `.` and `..` resolved by spelling, a trailing `/` dropped, and the text in
/// the platform's id form, so two spellings of one folder are one id.
pub fn normalized(path: &Path) -> PathBuf {
    let mut parts: Vec<Component> = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir if matches!(parts.last(), Some(Component::Normal(_))) => {
                parts.pop();
            }
            Component::ParentDir if matches!(parts.last(), Some(Component::RootDir)) => {}
            other => parts.push(other),
        }
    }
    let joined: PathBuf = parts.iter().collect();
    match joined.to_str() {
        Some(text) => PathBuf::from(platform::canonical_path_text(text)),
        None => joined,
    }
}

/// `#[serde(with = "file_url::directory")]` for a folder saved as a URL.
pub mod directory {
    use super::*;

    pub fn serialize<S: Serializer>(path: &Path, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&url_text(path, true))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<PathBuf, D::Error> {
        let text = String::deserialize(deserializer)?;
        path_from_url_text(&text)
            .ok_or_else(|| serde::de::Error::custom(format!("{text} is not a file URL")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_written_as_foundation_wrote_it() {
        let path = Path::new("/t/ !\"#$%&'()*+,-.:;<=>?@[\\]^_`{|}~\u{7f}x");
        assert_eq!(
            url_text(path, true),
            "file:///t/%20!%22%23$%25&'()*+,-.:;%3C=%3E%3F@%5B%5C%5D%5E_%60%7B%7C%7D~%7Fx/"
        );
        assert_eq!(url_text(Path::new("/t/a"), false), "file:///t/a");
    }

    #[test]
    fn a_url_reads_back_as_its_path_without_the_trailing_slash() {
        assert_eq!(
            path_from_url_text("file:///t/a%20b/"),
            Some(PathBuf::from("/t/a b"))
        );
        assert_eq!(path_from_url_text("/t/a"), None);
        assert_eq!(path_from_url_text("https://x/y"), None);
    }

    #[test]
    fn dot_segments_are_resolved_by_spelling() {
        assert_eq!(normalized(Path::new("/a/./b/../c/")), PathBuf::from("/a/c"));
        assert_eq!(normalized(Path::new("/../a")), PathBuf::from("/a"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_decomposed_name_foundation_wrote_reads_as_the_composed_one_git_prints() {
        assert_eq!(
            path_from_url_text("file:///Users/a/ree%CC%81po/"),
            Some(PathBuf::from("/Users/a/re\u{e9}po"))
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_decomposed_name_stays_its_own_bytes_on_linux() {
        assert_eq!(
            path_from_url_text("file:///a/ree%CC%81po/"),
            Some(PathBuf::from("/a/ree\u{301}po"))
        );
    }
}
