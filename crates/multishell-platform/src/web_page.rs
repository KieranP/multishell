//! A file's page in the window, drawn by WebKit in a view of its own beneath what GPUI draws.

#[cfg(feature = "test-support")]
mod fake;
#[cfg(not(feature = "test-support"))]
mod native;
mod picture;

#[cfg(feature = "test-support")]
pub use fake::{FakePage, ImageAnswer, PageRequest, WebPage, web_pages_for_test};
#[cfg(not(feature = "test-support"))]
pub use native::WebPage;
pub(crate) use picture::picture_pages;
pub use picture::take_page_pictures;
