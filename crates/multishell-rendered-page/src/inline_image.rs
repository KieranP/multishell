use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::remote_images::RemoteImage;

const SVG: &str = "image/svg+xml";
/// A browser tells one raster format from another by its bytes, whatever the type says.
const RASTER: &str = "image/png";

/// The length of all the image addresses a page for a browser holds. A browser reads the page
/// whole before it draws, and a README's screenshots come to a few megabytes.
pub const INLINE_IMAGES_LIMIT: usize = 48 << 20;

/// An image's bytes and the type a page is told they are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypedImage {
    pub mime_type: &'static str,
    pub bytes: Vec<u8>,
}

impl TypedImage {
    /// By its content, as a link called `.png` may lead to an SVG.
    pub fn of_worktree_file(bytes: Vec<u8>) -> Self {
        let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
        let is_markup = text.trim_ascii_start().starts_with(b"<");
        let mime_type = if is_markup { SVG } else { RASTER };
        Self { mime_type, bytes }
    }

    /// Its host chose the type, so only whether it is an SVG is taken from it.
    pub fn of_remote(image: RemoteImage) -> Self {
        let mime_type = if image.mime_type == SVG { SVG } else { RASTER };
        Self {
            mime_type,
            bytes: image.bytes,
        }
    }
}

/// An image as a `data:` address, which a browser draws without asking for anything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineImage(String);

impl InlineImage {
    pub fn of(image: &TypedImage) -> Self {
        Self(format!(
            "data:{};base64,{}",
            image.mime_type,
            STANDARD.encode(&image.bytes)
        ))
    }

    pub fn address(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worktree_image_is_an_svg_by_its_content_and_not_its_name() {
        for (bytes, mime_type) in [
            (&b"\xEF\xBB\xBF\n<svg/>"[..], SVG),
            (b"<?xml version=\"1.0\"?><svg/>", SVG),
            (b"\x89PNG", RASTER),
            (b"", RASTER),
        ] {
            let image = InlineImage::of(&TypedImage::of_worktree_file(bytes.to_vec()));
            let start = format!("data:{mime_type};base64,");
            assert!(image.address().starts_with(&start), "{image:?}");
        }
    }

    #[test]
    fn a_remote_hosts_own_words_never_reach_the_address() {
        let named = |mime_type: &str| {
            InlineImage::of(&TypedImage::of_remote(RemoteImage {
                bytes: b"x".to_vec(),
                mime_type: mime_type.to_owned(),
            }))
        };

        assert_eq!(named(SVG).address(), "data:image/svg+xml;base64,eA==");
        assert_eq!(
            named("image/x\" onerror=").address(),
            "data:image/png;base64,eA=="
        );
    }
}
