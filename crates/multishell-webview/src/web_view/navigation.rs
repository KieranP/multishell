use url::Url;

use crate::page_link::PageLink;

/// A navigation the view asks leave for.
pub(super) struct Asked<'page> {
    pub(super) address: Option<&'page str>,
    pub(super) is_click: bool,
    pub(super) opens_new_window: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Navigation {
    /// Let through, one fewer of the app's own loads being awaited.
    OwnLoad,
    WithinPage,
    /// Not in the view: the app acts on it.
    Follow(PageLink),
    /// A meta refresh, a form, a dropped file or Reload.
    Cancelled,
}

impl Navigation {
    pub(super) fn of(asked: &Asked<'_>, page_path: &str, awaits_own_load: bool) -> Self {
        let Some(address) = asked.address else {
            return Self::Cancelled;
        };
        if asked.is_click || asked.opens_new_window {
            let link = Url::parse(address).map_or(PageLink::Refused, |address| {
                PageLink::of(&address, asked.opens_new_window, page_path)
            });
            return match link {
                PageLink::WithinPage => Self::WithinPage,
                link => Self::Follow(link),
            };
        }
        if awaits_own_load {
            Self::OwnLoad
        } else {
            Self::Cancelled
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page_address::page_address;

    const PAGE: &str = "docs/guide.md";

    fn address_of(path: &str) -> String {
        page_address(path).unwrap().into()
    }

    fn click(address: &str) -> Asked<'_> {
        Asked {
            address: Some(address),
            is_click: true,
            opens_new_window: false,
        }
    }

    #[test]
    fn a_clicked_link_is_followed_by_the_app_unless_it_stays_on_the_page() {
        let within = format!("{}#usage", address_of(PAGE));
        let file = address_of("src/a.rs");
        let web = "https://example.com/";

        for awaits_own_load in [false, true] {
            let of = |asked: &Asked<'_>| Navigation::of(asked, PAGE, awaits_own_load);
            assert_eq!(of(&click(&within)), Navigation::WithinPage);
            assert_eq!(
                of(&click(&file)),
                Navigation::Follow(PageLink::WorktreeFile("src/a.rs".to_owned()))
            );
            assert_eq!(
                of(&click(web)),
                Navigation::Follow(PageLink::WebPage(web.to_owned()))
            );
            for refused in ["mailto:a@example.com", "https://[", "docs"] {
                let link = Navigation::Follow(PageLink::Refused);
                assert_eq!(of(&click(refused)), link, "{refused}");
            }
        }
    }

    #[test]
    fn a_new_window_leaves_the_page_even_for_a_part_of_it_and_without_a_click() {
        let part = format!("{}#usage", address_of(PAGE));
        for is_click in [false, true] {
            let asked = Asked {
                address: Some(&part),
                is_click,
                opens_new_window: true,
            };
            assert_eq!(
                Navigation::of(&asked, PAGE, true),
                Navigation::Follow(PageLink::WorktreeFile(PAGE.to_owned()))
            );
        }
    }

    #[test]
    fn what_no_one_clicked_is_let_through_only_while_the_apps_own_load_is_awaited() {
        let page = address_of(PAGE);
        for address in [page.as_str(), "https://example.com/", "file:///etc/hosts"] {
            let asked = Asked {
                is_click: false,
                ..click(address)
            };
            assert_eq!(Navigation::of(&asked, PAGE, true), Navigation::OwnLoad);
            assert_eq!(Navigation::of(&asked, PAGE, false), Navigation::Cancelled);
        }
    }

    #[test]
    fn a_navigation_to_no_address_is_cancelled() {
        let asked = Asked {
            address: None,
            ..click("")
        };
        assert_eq!(Navigation::of(&asked, PAGE, true), Navigation::Cancelled);
    }
}
