//! A Markdown or SVG file's page as HTML, for a file tab's Rendered side to lay out. Why each
//! choice went as it did: Docs/design/files/rendered-tabs.md.

mod html;
mod markdown;
mod page;
mod style;
mod xml_declaration;

pub use page::{markdown_page, svg_page};
pub use style::{PageColor, PageColors, PageStyle};
