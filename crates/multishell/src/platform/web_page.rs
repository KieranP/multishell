//! A file's page in the window, drawn by WebKit in a view of its own beneath what GPUI draws.

#[cfg(test)]
mod fake;
#[cfg(not(test))]
mod native;

#[cfg(test)]
pub(crate) use fake::{FakePage, PageRequest, WebPage, web_pages_for_test};
#[cfg(not(test))]
pub(crate) use native::WebPage;
