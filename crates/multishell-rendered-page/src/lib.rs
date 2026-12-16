//! A Markdown or SVG file's page, from its text to pixels, and the remote images it draws, for a
//! file tab's Rendered side. Why each choice: Docs/design/files/rendered-tabs.md.

mod drawn_page;
mod html;
mod markdown;
mod page;
mod remote_images;
mod style;
mod xml_declaration;

pub use drawn_page::{
    DrawnPage, ImageAddress, ImageReply, PageArea, PageLayout, PageNotDrawn, PagePixels, PageSize,
    PageViewport,
};
pub use page::{markdown_page, svg_page};
pub use remote_images::{RemoteImage, RemoteImageRefused, RemoteImages};
pub use style::{PageColor, PageColors, PageStyle};
