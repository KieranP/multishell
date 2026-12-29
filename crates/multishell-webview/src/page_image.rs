use url::{Position, Url};

use crate::page_address::worktree_path;
use crate::remote_images::REMOTE_IMAGE_SCHEME;

const SVG: &str = "image/svg+xml";
/// The MIME sniffing standard has a browser tell PNG, JPEG, GIF, WebP, BMP and ICO by their bytes,
/// whatever the type says.
const RASTER: &str = "image/png";

/// An image a page names, to be read before the page is written.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PageImage {
    /// The file at this path from the worktree's root.
    Worktree(String),
    /// The one at this `https:` address.
    Remote(Url),
}

impl PageImage {
    /// `None` for an address the app answers no page for.
    pub(crate) fn at(address: &Url) -> Option<Self> {
        if address.scheme() == REMOTE_IMAGE_SCHEME {
            let rest = &address[Position::AfterScheme..];
            let is_absolute = rest.starts_with("://");
            let web_address = is_absolute.then(|| Url::parse(&format!("https{rest}")).ok());
            return web_address.flatten().map(Self::Remote);
        }
        worktree_path(address).map(Self::Worktree)
    }
}

/// An image's bytes and the type a page is told they are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypedImage {
    pub mime_type: &'static str,
    pub(crate) bytes: Vec<u8>,
}

impl TypedImage {
    pub(crate) fn svg(bytes: Vec<u8>) -> Self {
        let mime_type = SVG;
        Self { mime_type, bytes }
    }

    /// By its content, as a link called `.png` may lead to an SVG.
    pub fn of_worktree_file(bytes: Vec<u8>) -> Self {
        let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
        let is_markup = text.trim_ascii_start().starts_with(b"<");
        let mime_type = if is_markup { SVG } else { raster_type(&bytes) };
        Self { mime_type, bytes }
    }

    /// Its host chose the type, so only whether it is an SVG is taken from it.
    pub(crate) fn of_remote(bytes: Vec<u8>, mime_type: &str) -> Self {
        let mime_type = if mime_type == SVG { SVG } else { RASTER };
        Self { mime_type, bytes }
    }
}

/// Named where the sniffing standard has no pattern for the format.
fn raster_type(bytes: &[u8]) -> &'static str {
    const JPEG_XL_CONTAINER: &[u8] = b"\0\0\0\x0cJXL \r\n\x87\n";
    if bytes.starts_with(b"\xff\x0a") || bytes.starts_with(JPEG_XL_CONTAINER) {
        return "image/jxl";
    }
    match bytes.get(4..12) {
        Some(b"ftypavif" | b"ftypavis") => "image/avif",
        Some(b"ftypheic" | b"ftypheix") => "image/heic",
        _ => RASTER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_named_under_the_apps_scheme_is_the_one_at_its_https_address() {
        let at = |address: &str| PageImage::at(&Url::parse(address).unwrap());

        for rest in ["://h.example/a%20b.png?c=1&d=2", "://h.example:8443/a.png"] {
            let web_address = Url::parse(&format!("https{rest}")).unwrap();
            assert_eq!(
                at(&format!("multishell-remote{rest}")),
                Some(PageImage::Remote(web_address))
            );
        }
        for address in [
            "https://h.example/a.png",
            "http://h.example/a.png",
            "multishell-remote:h.example/a.png",
            "multishell-remote://",
        ] {
            assert_eq!(at(address), None, "{address}");
        }
    }

    #[test]
    fn a_worktree_image_is_typed_by_its_content() {
        for (bytes, mime_type) in [
            (&b"\xEF\xBB\xBF\n<svg/>"[..], SVG),
            (b"<?xml version=\"1.0\"?><svg/>", SVG),
            (b"\x89PNG", RASTER),
            (b"\0\0\0\x20ftypavif\0\0\0\0", "image/avif"),
            (b"\0\0\0\x24ftypheic\0\0\0\0", "image/heic"),
            (b"\0\0\0\x14ftypqt  \0\0\0\0", RASTER),
            (b"\xff\x0a\xfa", "image/jxl"),
            (b"\0\0\0\x0cJXL \r\n\x87\n\0", "image/jxl"),
            (b"", RASTER),
        ] {
            let image = TypedImage::of_worktree_file(bytes.to_vec());
            assert_eq!(image.mime_type, mime_type, "{bytes:?}");
        }
    }

    #[test]
    fn a_remote_hosts_own_words_are_never_the_type() {
        for (given, mime_type) in [(SVG, SVG), ("image/x\" onerror=", RASTER)] {
            assert_eq!(
                TypedImage::of_remote(Vec::new(), given).mime_type,
                mime_type
            );
        }
    }
}
