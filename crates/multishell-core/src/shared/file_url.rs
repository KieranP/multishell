//! A path saved as a URL: `file://` and the path with
//! every byte outside its path set percent-encoded, a folder ending in `/`.

use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use percent_encoding::{AsciiSet, CONTROLS, percent_decode_str, percent_encode};
use serde::{Deserialize, Deserializer, Serializer};

use super::path_id::path_as_id;

const SCHEME: &str = "file://";

/// All but the bytes macOS's `URLPathAllowedCharacterSet` leaves bare, as the URLs in
/// saved files do.
const ENCODED_IN_A_PATH: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'[')
    .add(b'\\')
    .add(b']')
    .add(b'^')
    .add(b'`')
    .add(b'{')
    .add(b'|')
    .add(b'}');

/// `folder` as a URL string, ending in `/`.
fn url_text(folder: &Path) -> String {
    let bytes = folder.as_os_str().as_bytes();
    let mut text = format!("{SCHEME}{}", percent_encode(bytes, ENCODED_IN_A_PATH));
    if !text.ends_with('/') {
        text.push('/');
    }
    text
}

/// The path a `file://` URL names, or a URL's path with no scheme, as a hand edit may leave;
/// `None` for any other text.
fn path_from_url_text(text: &str) -> Option<PathBuf> {
    let encoded = match text.strip_prefix(SCHEME) {
        Some(rest) => rest.strip_prefix("localhost").unwrap_or(rest),
        None => text,
    };
    if !encoded.starts_with('/') {
        return None;
    }
    let path = OsString::from_vec(percent_decode_str(encoded).collect());
    Some(path_as_id(Path::new(&path)))
}

/// `#[serde(with = "file_url::directory")]` for a folder saved as a URL.
pub(crate) mod directory {
    use super::*;

    pub(crate) fn serialize<S: Serializer>(
        path: &impl AsRef<Path>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&url_text(path.as_ref()))
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>, F: From<PathBuf>>(
        deserializer: D,
    ) -> Result<F, D::Error> {
        let text = String::deserialize(deserializer)?;
        path_from_url_text(&text)
            .map(F::from)
            .ok_or_else(|| serde::de::Error::custom(format!("{text} is not a file URL")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_written_with_only_the_bytes_a_url_path_allows_left_bare() {
        let path = Path::new("/t/ !\"#$%&'()*+,-.:;<=>?@[\\]^_`{|}~\u{7f}x");
        assert_eq!(
            url_text(path),
            "file:///t/%20!%22%23$%25&'()*+,-.:;%3C=%3E%3F@%5B%5C%5D%5E_%60%7B%7C%7D~%7Fx/"
        );
        assert_eq!(url_text(Path::new("/")), "file:///");
        assert_eq!(url_text(Path::new("/t/\u{e9}")), "file:///t/%C3%A9/");
    }

    #[test]
    fn a_url_reads_back_as_its_path_without_the_trailing_slash() {
        assert_eq!(
            path_from_url_text("file:///t/a%20b/"),
            Some(PathBuf::from("/t/a b"))
        );
        assert_eq!(path_from_url_text("https://x/y"), None);
    }

    #[test]
    fn a_path_written_by_hand_without_its_scheme_reads_as_that_path() {
        for (written, path) in [
            ("/t/a", "/t/a"),
            ("/t/a b/", "/t/a b"),
            ("/t/a%20b", "/t/a b"),
        ] {
            assert_eq!(path_from_url_text(written), Some(PathBuf::from(path)));
        }
        assert_eq!(path_from_url_text("t/a"), None);
        assert_eq!(path_from_url_text(""), None);
    }

    #[test]
    fn a_percent_without_two_hex_digits_after_it_stays_as_written() {
        for name in ["100%", "%4", "%zz", "50%+5x", "%-1"] {
            assert_eq!(
                path_from_url_text(&format!("file:///{name}")),
                Some(PathBuf::from(format!("/{name}")))
            );
        }
        assert_eq!(
            path_from_url_text("file:///%C3%a9%20"),
            Some(PathBuf::from("/\u{e9} "))
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_decomposed_name_in_a_saved_url_reads_as_the_composed_one_git_prints() {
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
