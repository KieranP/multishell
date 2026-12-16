//! A Markdown or SVG file as an HTML page for a file tab's Rendered side: the document, the
//! addresses on it, and the fetching of its remote images. The system draws it. Why each choice:
//! Docs/design/files/rendered-tabs.md.

mod html;
mod markdown;
mod page;
mod page_address;
mod page_link;
mod remote_images;
mod style;
#[cfg(target_os = "macos")]
mod web_view;
mod xml_declaration;

pub use page::{markdown_page, svg_page};
pub use page_address::{page_address, worktree_path};
pub use page_link::PageLink;
pub use remote_images::{RemoteImage, RemoteImageRefused, RemoteImages};
pub use style::{CodeFace, PageColor, PageColors, PageStyle};
#[cfg(target_os = "macos")]
pub use web_view::{PageEvent, PageView};
