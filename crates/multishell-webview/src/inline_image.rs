use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::page_image::TypedImage;

/// The length of all the image addresses a page for a browser holds. A browser reads the page
/// whole before it draws, and a README's screenshots come to a few megabytes.
pub const INLINE_IMAGES_LIMIT: usize = 48 << 20;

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
    fn an_inline_images_address_holds_its_type_and_bytes() {
        let image = TypedImage {
            mime_type: "image/svg+xml",
            bytes: b"x".to_vec(),
        };

        let address = "data:image/svg+xml;base64,eA==";
        assert_eq!(InlineImage::of(&image).address(), address);
    }
}
