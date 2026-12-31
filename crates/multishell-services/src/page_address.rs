//! The web address of a page `gh` told us of, or was sent by a check's poster.

use url::Url;

/// `None` for one `Url` would repair, resolving a `..` or dropping a tab: `gh`
/// is handed the text itself, and could take it for another page.
pub(super) fn page_as_written(text: &str) -> Option<Url> {
    let before_query = text.split(['?', '#']).next()?;
    let (_, host_and_path) = before_query.split_once("://")?;
    let is_plain = before_query
        .bytes()
        .all(|it| it.is_ascii_graphic() && !matches!(it, b'\\' | b'%'));
    let has_dot_part = host_and_path.split('/').any(|it| matches!(it, "." | ".."));
    if !is_plain || has_dot_part {
        return None;
    }
    Url::parse(text).ok()
}
