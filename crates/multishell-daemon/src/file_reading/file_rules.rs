//! Which files a click opens as text, as an image, or in the desktop's own app,
//! by name and by the file's start; see docs/design/files/file-tabs.md.

use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::TEXT_START_LENGTH;
use super::default_application_extensions::DEFAULT_APPLICATION_EXTENSIONS;
use super::text_decoding::reads_as_text;
use super::text_extensions::TEXT_EXTENSIONS;

/// What GPUI's own decoder reads. An SVG is text, which wins.
const IMAGE_EXTENSIONS: [&str; 9] = [
    "bmp", "gif", "ico", "jpeg", "jpg", "png", "tif", "tiff", "webp",
];

/// What macOS 27.3 decodes past those, by the name it types as an image and not
/// as text.
const MACOS_IMAGE_EXTENSIONS: [&str; 61] = [
    "3fr", "arw", "astc", "atx", "avci", "avif", "axr", "cr2", "cr3", "crw", "dcm", "dcr", "dds",
    "dib", "dicom", "dng", "dxo", "erf", "exr", "fff", "hdr", "heic", "heics", "heif", "hif",
    "icns", "iiq", "j2c", "j2k", "jp2", "jpe", "jpf", "jpx", "jxl", "ktx", "ktx2", "mos", "mpo",
    "mrw", "nef", "nefx", "nrw", "pbm", "pct", "pef", "pfm", "pgm", "pic", "pict", "ppm", "psd",
    "pvr", "raf", "raw", "rw2", "rwl", "sgi", "sr2", "srf", "srw", "tga",
];

/// The images an app draws in a tab. A request says which, as a host's daemon
/// answers an app on either system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DrawnImages {
    OnMacOs,
    Elsewhere,
}

impl DrawnImages {
    /// What an app of this build draws.
    pub(crate) fn here() -> DrawnImages {
        match cfg!(target_os = "macos") {
            true => DrawnImages::OnMacOs,
            false => DrawnImages::Elsewhere,
        }
    }

    pub(super) fn include(self, name: &str) -> bool {
        is_drawn_on_every_system(name)
            || self == DrawnImages::OnMacOs && has_extension_in(name, &MACOS_IMAGE_EXTENSIONS)
    }
}

pub(super) fn is_drawn_on_every_system(name: &str) -> bool {
    has_extension_in(name, &IMAGE_EXTENSIONS)
}

pub(super) fn has_extension_in(name: &str, extensions: &[&str]) -> bool {
    extension(name).is_some_and(|it| extensions.contains(&it.as_str()))
}

fn extension(name: &str) -> Option<String> {
    let file_name = name.rsplit('/').next()?;
    let (stem, extension) = file_name.rsplit_once('.')?;
    (!stem.is_empty()).then(|| extension.to_ascii_lowercase())
}

/// Whether an app of this build draws it in a tab. A daemon asks the request's
/// `DrawnImages`.
pub fn opens_as_image(name: &str) -> bool {
    DrawnImages::here().include(name)
}

/// A PDF goes to the desktop's app, never a tab.
pub(super) fn opens_in_default_application(name: &str) -> bool {
    extension(name).as_deref() == Some("pdf")
}

/// Whether macOS types the name as text, so a Latin-1 `.txt` opens.
fn is_typed_as_text(name: &str) -> bool {
    has_extension_in(name, &TEXT_EXTENSIONS)
}

/// Whether a clicked link's file goes to the desktop's own app.
pub(super) fn link_opens_in_default_application(name: &str) -> bool {
    DrawnImages::OnMacOs.include(name) || has_extension_in(name, &DEFAULT_APPLICATION_EXTENSIONS)
}

/// Whether a name alone says its file is text, or of a kind a link may open.
pub fn names_a_kind_links_open(name: &str) -> bool {
    link_opens_in_default_application(name) || is_typed_as_text(name)
}

/// Typed as text by its name, or its start reading as text; never a PDF.
pub(super) fn opens_as_text(name: &str, start: &[u8], is_cut: bool) -> bool {
    !opens_in_default_application(name) && (is_typed_as_text(name) || reads_as_text(start, is_cut))
}

/// The first bytes of a regular file.
pub(super) struct FileStart {
    pub(super) bytes: Vec<u8>,
    pub(super) is_cut: bool,
}

/// The part of a file's bytes its kind is told by, and whether that cuts it short.
pub(super) fn text_start(bytes: &[u8]) -> (&[u8], bool) {
    let start = bytes.get(..TEXT_START_LENGTH).unwrap_or(bytes);
    (start, start.len() < bytes.len())
}

/// `None` where nothing regular is there to read.
pub(super) fn file_start(file: &Path) -> Option<FileStart> {
    let metadata = std::fs::metadata(file).ok()?;
    if !metadata.is_file() {
        return None;
    }
    let mut bytes = Vec::with_capacity(TEXT_START_LENGTH);
    let opened = std::fs::File::open(file).ok()?;
    opened
        .take(TEXT_START_LENGTH as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(FileStart {
        is_cut: metadata.len() > bytes.len() as u64,
        bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_opens_by_its_name_and_an_svg_is_text() {
        assert!(opens_as_image("art/logo.PNG"));
        assert!(!opens_as_image("art/logo.svg"));
        assert!(!opens_as_image(".png"));
        assert!(opens_in_default_application("docs/spec.pdf"));
    }

    #[test]
    fn an_app_on_a_mac_opens_as_images_what_macos_decodes_and_one_elsewhere_does_not() {
        for name in ["photo.HEIC", "icon.icns", "a.avif", "a.jxl", "a.psd"] {
            assert!(DrawnImages::OnMacOs.include(name), "{name}");
            assert!(!DrawnImages::Elsewhere.include(name), "{name}");
        }
        for name in ["logo.png", "photo.JPG", "a.webp"] {
            assert!(DrawnImages::OnMacOs.include(name), "{name}");
            assert!(DrawnImages::Elsewhere.include(name), "{name}");
        }
        assert!(!DrawnImages::OnMacOs.include("photo.orf"));
    }

    #[test]
    fn a_file_opens_as_text_by_its_type_or_its_start_but_never_a_pdf() {
        assert!(opens_as_text("main.rs", b"fn main() {}\n", false));
        assert!(opens_as_text("notes.txt", b"caf\xe9\n", false));
        assert!(!opens_as_text("blob.bin", b"caf\xe9\n", false));
        assert!(!opens_as_text("spec.pdf", b"%PDF-1.7\n", false));
    }

    #[test]
    fn a_name_macos_types_as_text_opens_whatever_the_files_bytes() {
        for name in [
            "a.c",
            "A.Java",
            "a.php",
            "a.py",
            "a.sql",
            "a.ini",
            "run.command",
            "run.tool",
            "game.pgn",
            "notes.enex",
        ] {
            assert!(opens_as_text(name, b"caf\xe9\n", false), "{name}");
        }
        assert!(opens_as_text("utf16.txt", b"\xff\xfea\0", false));
        for name in ["clip.ts", "a.rs", "Makefile", ".c"] {
            assert!(!opens_as_text(name, b"caf\xe9\n", false), "{name}");
        }
    }
}
