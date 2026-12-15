//! Which files a click opens as text, as an image, or in the desktop's own app,
//! by name and by the file's start; see Docs/design/files/file-tabs.md.

use std::io::Read;
use std::path::Path;

use super::text_decoding::reads_as_text;

/// What the app's image decoder reads. An SVG is text, which wins.
const IMAGE_EXTENSIONS: [&str; 9] = [
    "bmp", "gif", "ico", "jpeg", "jpg", "png", "tif", "tiff", "webp",
];

/// Names macOS types as text whatever their bytes, so a Latin-1 `.txt` opens.
pub(super) const TEXT_EXTENSIONS: [&str; 12] = [
    "csv", "htm", "html", "log", "markdown", "md", "rtf", "text", "tsv", "txt", "xml", "yaml",
];

pub(super) fn extension(name: &str) -> Option<String> {
    let file_name = name.rsplit('/').next()?;
    let (stem, extension) = file_name.rsplit_once('.')?;
    (!stem.is_empty()).then(|| extension.to_ascii_lowercase())
}

pub fn opens_as_image(name: &str) -> bool {
    extension(name).is_some_and(|it| IMAGE_EXTENSIONS.contains(&it.as_str()))
}

/// A PDF goes to the desktop's app, never a tab.
pub fn opens_in_default_application(name: &str) -> bool {
    extension(name).as_deref() == Some("pdf")
}

/// Typed as text by its name, or its start reading as text; never a PDF.
pub(super) fn opens_as_text(name: &str, start: &[u8], is_cut: bool) -> bool {
    if opens_in_default_application(name) {
        return false;
    }
    let is_typed_as_text = extension(name).is_some_and(|it| TEXT_EXTENSIONS.contains(&it.as_str()));
    (is_typed_as_text && !start.contains(&0)) || reads_as_text(start, is_cut)
}

/// The first bytes of a regular file.
pub(super) struct FileStart {
    pub(super) bytes: Vec<u8>,
    pub(super) is_cut: bool,
}

/// `None` where nothing regular is there to read.
pub(super) fn file_start(file: &Path, length: usize) -> Option<FileStart> {
    let metadata = std::fs::metadata(file).ok()?;
    if !metadata.is_file() {
        return None;
    }
    let mut bytes = Vec::with_capacity(length);
    let opened = std::fs::File::open(file).ok()?;
    opened.take(length as u64).read_to_end(&mut bytes).ok()?;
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
    fn a_file_opens_as_text_by_its_type_or_its_start_but_never_a_pdf() {
        assert!(opens_as_text("main.rs", b"fn main() {}\n", false));
        assert!(opens_as_text("notes.txt", b"caf\xe9\n", false));
        assert!(!opens_as_text("blob.bin", b"caf\xe9\n", false));
        assert!(!opens_as_text("spec.pdf", b"%PDF-1.7\n", false));
    }
}
