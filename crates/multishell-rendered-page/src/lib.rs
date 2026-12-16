//! A Markdown or SVG file's page as HTML and the remote images it draws, for a file tab's
//! Rendered side to lay out. Why each choice: Docs/design/files/rendered-tabs.md.

mod html;
mod markdown;
mod page;
mod remote_images;
mod style;
mod xml_declaration;

pub use page::{markdown_page, svg_page};
pub use remote_images::{RemoteImage, RemoteImageRefused, RemoteImages};
pub use style::{PageColor, PageColors, PageStyle};
