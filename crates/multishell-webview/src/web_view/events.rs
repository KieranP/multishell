use crate::page_link::PageLink;

/// What a page's view tells of it, on the main thread and never from within a call to the view.
#[derive(Clone, Debug, PartialEq)]
pub enum PageEvent {
    /// The page is on the screen. Nothing comes while its view is out of sight.
    Painted,
    /// The page's text, for a find to search. It comes before `Loaded`.
    TextRead(String),
    /// The page and its images have loaded, at its top.
    Loaded,
    /// A scroll settled this far down, in the page's own pixels.
    Scrolled(f64),
    /// Never a link within the page, which the view scrolls to.
    LinkClicked(PageLink),
    /// WebKit's process for the page ended, and the page is loading again.
    ProcessEnded,
}

impl PageEvent {
    /// As `page_script.js` writes it.
    pub(super) fn posted(message: &str) -> Option<Self> {
        match message.split_once(' ') {
            None if message == "painted" => Some(Self::Painted),
            Some(("scrolled", offset)) => offset.parse().ok().map(Self::Scrolled),
            Some(("text", text)) => Some(Self::TextRead(text.to_owned())),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_apps_script_writes_is_an_event() {
        for (message, event) in [
            ("painted", Some(PageEvent::Painted)),
            ("scrolled 120.5", Some(PageEvent::Scrolled(120.5))),
            ("scrolled 0", Some(PageEvent::Scrolled(0.0))),
            (
                "text a  b\n",
                Some(PageEvent::TextRead("a  b\n".to_owned())),
            ),
            ("text ", Some(PageEvent::TextRead(String::new()))),
            ("scrolled", None),
            ("scrolled far", None),
            ("", None),
        ] {
            assert_eq!(PageEvent::posted(message), event, "{message}");
        }
    }
}
