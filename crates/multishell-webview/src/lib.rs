//! A Markdown or SVG file as an HTML page the system draws for a file tab's Rendered side, and the
//! fetching of its remote images. Why each choice: docs/design/files/rendered-tabs.md.
#![cfg_attr(
    test,
    allow(
        clippy::let_underscore_must_use,
        clippy::string_slice,
        reason = "a panic is how a test fails, and what it leaves behind goes with its folder"
    )
)]

mod html;
mod inline_image;
mod markdown;
mod page;
mod page_address;
mod page_image;
mod page_kind;
mod page_link;
mod remote_images;
mod replaced_ranges;
mod style;
#[cfg(target_os = "macos")]
mod web_view;
mod xml_declaration;

pub use inline_image::{INLINE_IMAGES_LIMIT, InlineImage};
pub use page::{BrowserPage, window_page};
pub use page_address::page_address;
pub use page_image::{PageImage, TypedImage};
pub use page_kind::PageKind;
pub use page_link::PageLink;
pub use remote_images::{RemoteImageError, RemoteImages};
pub use style::{CodeFace, CodeFamily, CodeFont, PageColor, PageColors, PageStyle};
#[cfg(target_os = "macos")]
pub use web_view::{ImageRequest, PageEvent, PageView};
