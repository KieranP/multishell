use url::Url;

use crate::page_address::worktree_path;

/// What a click on a page's link may do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageLink {
    /// Scroll to a part of the page, which the view does by itself.
    WithinPage,
    /// Open the file at this path from the worktree's root.
    WorktreeFile(String),
    /// Open this `http:` or `https:` address in the default browser.
    WebPage(String),
    Refused,
}

impl PageLink {
    /// `address` as the view resolved it on the page of the file at `page_path`. A new window
    /// leaves the page even for a part of it.
    pub fn of(address: &str, opens_new_window: bool, page_path: &str) -> Self {
        let Ok(url) = Url::parse(address) else {
            return Self::Refused;
        };
        if matches!(url.scheme(), "http" | "https") {
            return Self::WebPage(url.into());
        }
        let Some(path) = worktree_path(address) else {
            return Self::Refused;
        };
        let is_this_page = path == page_path && url.query().is_none();
        if is_this_page && url.fragment().is_some() && !opens_new_window {
            return Self::WithinPage;
        }
        Self::WorktreeFile(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page_address::page_address;

    fn link(page: &str, written: &str) -> PageLink {
        let resolved = Url::parse(&page_address(page))
            .unwrap()
            .join(written)
            .unwrap();
        PageLink::of(resolved.as_str(), false, page)
    }

    fn file(path: &str) -> PageLink {
        PageLink::WorktreeFile(path.to_owned())
    }

    #[test]
    fn a_web_link_is_a_page_a_worktree_link_a_file_and_any_other_refused() {
        let web = "https://example.com/docs";
        assert_eq!(link("README.md", web), PageLink::WebPage(web.to_owned()));
        assert_eq!(
            link("README.md", "HTTP://Example.com"),
            PageLink::WebPage("http://example.com/".to_owned())
        );
        assert_eq!(link("docs/a.md", "../src/a%20b.rs"), file("src/a b.rs"));
        assert_eq!(link("docs/a.md", "/LICENSE?raw=1#top"), file("LICENSE"));
        for refused in [
            "mailto:a@example.com",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "multishell-remote://example.com/a.png",
            "a%2F..%2F..%2Fb",
            "docs/",
        ] {
            assert_eq!(link("README.md", refused), PageLink::Refused, "{refused}");
        }
        assert_eq!(PageLink::of("docs", false, "a.md"), PageLink::Refused);
    }

    #[test]
    fn only_a_fragment_on_the_pages_own_address_stays_within_the_page() {
        for within in ["#rate-limits", "README.md#usage", "#"] {
            assert_eq!(link("README.md", within), PageLink::WithinPage, "{within}");
        }
        assert_eq!(link("README.md", "api.md#usage"), file("api.md"));
        assert_eq!(link("README.md", "README.md"), file("README.md"));
        assert_eq!(
            link("README.md", "README.md?plain=1#usage"),
            file("README.md")
        );
    }

    #[test]
    fn the_pages_own_path_may_be_escaped_in_either_case() {
        assert_eq!(
            link("café notes.md", "caf%c3%a9%20notes.md#x"),
            PageLink::WithinPage
        );
    }

    #[test]
    fn a_fragment_for_a_new_window_opens_the_file() {
        let address = format!("{}#usage", page_address("README.md"));

        assert_eq!(PageLink::of(&address, true, "README.md"), file("README.md"));
    }
}
