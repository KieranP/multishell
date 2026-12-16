//! A page's body for a browser outside the app, which asks the app for nothing: its images are in
//! it, and its links name what a browser can open.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use url::Url;

use super::tags::{self, Attributed, Markup, Tag};
use super::unescaped;
use crate::inline_image::{INLINE_IMAGES_LIMIT, InlineImage};
use crate::page_address::{page_address, worktree_path};
use crate::page_link::PageLink;
use crate::remote_images::REMOTE_IMAGE_PREFIX;

/// An image a page names, to be read before the page is written.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PageImage {
    /// The file at this path from the worktree's root.
    Worktree(String),
    /// The address `RemoteImages::fetch` takes.
    Remote(String),
}

impl PageImage {
    /// `None` for an address the app answers no page for.
    pub(crate) fn at(address: &str) -> Option<Self> {
        if address.starts_with(REMOTE_IMAGE_PREFIX) {
            return Some(Self::Remote(address.to_owned()));
        }
        worktree_path(address).map(Self::Worktree)
    }
}

/// Each image `body` draws, once and in its order.
pub(crate) fn images(body: &str, page_path: &str) -> Vec<PageImage> {
    let page = page_address(page_path);
    let mut seen = HashSet::new();
    let mut images = Vec::new();
    for markup in tags::split(body) {
        let Markup::OpeningTag(tag) = markup else {
            continue;
        };
        for address in drawn_addresses(&tag) {
            if let Some(image) = named_image(&address, &page)
                && seen.insert(image.clone())
            {
                images.push(image);
            }
        }
    }
    images
}

fn drawn_addresses(tag: &Tag<'_>) -> Vec<String> {
    let is_image = tag.is_named("img");
    if !is_image && !tag.is_named("source") {
        return Vec::new();
    }
    let source = tag.value("src").filter(|_| is_image).map(unescaped);
    let candidates = tag.value("srcset").map(unescaped).unwrap_or_default();
    let candidates = candidates_of(&candidates);
    source
        .into_iter()
        .chain(candidates.into_iter().map(|it| it.address.to_owned()))
        .collect()
}

/// `body` with each image of `inlined` in it. One not there, or past the limit on all a page
/// holds, loses its address, so a browser writes its alt text. `worktree` is `None` where the
/// browser cannot reach its files, whose links are then plain text.
pub(crate) fn rewritten(
    body: &str,
    page_path: &str,
    inlined: &HashMap<PageImage, InlineImage>,
    worktree: Option<&Path>,
) -> String {
    let page = page_address(page_path);
    let mut room = INLINE_IMAGES_LIMIT;
    let mut inline = |address: &str| {
        let address = address.trim_ascii();
        if is_inline(address) {
            return Some(address.to_owned());
        }
        let image = inlined.get(&named_image(address, &page)?)?;
        room = room.checked_sub(image.address().len())?;
        Some(image.address().to_owned())
    };
    let mut html = String::with_capacity(body.len());
    for markup in tags::split(body) {
        match markup {
            Markup::OpeningTag(tag) => html.push_str(&tag.with_attributes(|name, value| {
                if name.eq_ignore_ascii_case("src") {
                    valued_or_dropped(inline(&unescaped(value)))
                } else if name.eq_ignore_ascii_case("srcset") {
                    valued_or_dropped(inlined_candidates(&unescaped(value), &mut inline))
                } else if ["href", "xlink:href"]
                    .iter()
                    .any(|link| name.eq_ignore_ascii_case(link))
                {
                    valued_or_dropped(link_for_browser(&unescaped(value), page_path, worktree))
                } else {
                    Attributed::AsWritten
                }
            })),
            Markup::Other(text) => html.push_str(text),
        }
    }
    html
}

fn valued_or_dropped(value: Option<String>) -> Attributed {
    value.map_or(Attributed::Dropped, Attributed::Valued)
}

fn is_inline(address: &str) -> bool {
    address
        .split_at_checked("data:".len())
        .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("data:"))
}

/// The image at `address` on the page at `page`, `None` for one the app's own view refuses too.
fn named_image(address: &str, page: &str) -> Option<PageImage> {
    let resolved = Url::parse(page).ok()?.join(address).ok()?;
    PageImage::at(resolved.as_str())
}

fn link_for_browser(address: &str, page_path: &str, worktree: Option<&Path>) -> Option<String> {
    let resolved = Url::parse(&page_address(page_path))
        .ok()?
        .join(address)
        .ok()?;
    match PageLink::of(resolved.as_str(), false, page_path) {
        PageLink::WithinPage => Some(format!("#{}", resolved.fragment().unwrap_or_default())),
        PageLink::WebPage(address) => Some(address),
        PageLink::WorktreeFile(path) => {
            let mut file = Url::from_file_path(worktree?.join(path)).ok()?;
            file.set_fragment(resolved.fragment());
            Some(file.into())
        }
        PageLink::Refused => None,
    }
}

struct Candidate<'srcset> {
    address: &'srcset str,
    /// Its width or density, empty for neither.
    descriptor: &'srcset str,
}

/// As the HTML standard splits a `srcset`: an address runs to a space, so it may hold commas.
fn candidates_of(srcset: &str) -> Vec<Candidate<'_>> {
    let mut candidates = Vec::new();
    let mut rest = srcset;
    loop {
        rest = rest.trim_start_matches(|it: char| it.is_ascii_whitespace() || it == ',');
        if rest.is_empty() {
            return candidates;
        }
        let end = rest
            .find(|it: char| it.is_ascii_whitespace())
            .unwrap_or(rest.len());
        let (written, after) = rest.split_at(end);
        let address = written.trim_end_matches(',');
        let descriptor_end = if address.len() < written.len() {
            0
        } else {
            after.find(',').unwrap_or(after.len())
        };
        candidates.push(Candidate {
            address,
            descriptor: after[..descriptor_end].trim_ascii(),
        });
        rest = &after[descriptor_end..];
    }
}

fn inlined_candidates(
    srcset: &str,
    inline: &mut impl FnMut(&str) -> Option<String>,
) -> Option<String> {
    let candidates: Vec<String> = candidates_of(srcset)
        .into_iter()
        .filter_map(|it| Some(format!("{} {}", inline(it.address)?, it.descriptor)))
        .collect();
    (!candidates.is_empty()).then(|| candidates.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::for_page;
    use crate::inline_image::TypedImage;
    use crate::markdown::to_html;

    const PAGE: &str = "docs/a b/README.md";

    fn worktree(path: &str) -> PageImage {
        PageImage::Worktree(path.to_owned())
    }

    fn remote(address: &str) -> PageImage {
        PageImage::Remote(address.to_owned())
    }

    fn png(text: &str) -> InlineImage {
        InlineImage::of(&TypedImage::of_worktree_file(text.as_bytes().to_vec()))
    }

    fn linked(markdown: &str, root: Option<&str>) -> String {
        let body = for_page(&to_html(markdown));
        rewritten(&body, PAGE, &HashMap::new(), root.map(Path::new))
    }

    #[test]
    fn a_pages_images_are_those_it_draws_from_its_worktree_or_over_https_once_each() {
        let body = for_page(
            "<picture><source srcset=\"https://h/d.png?a=1&amp;b=2, ../d@2x.png 2x\">\
             <img src=\"caf%C3%A9.png\"></picture><img src='café.png' srcset='/c.png'>\
             <img src=\"data:image/png;base64,AA==\"><img src=\"http://h/plain.png\">\
             <img src=\"a%2F..%2F..%2Fb.png\"><video src=\"film.mp4\"></video><a href=\"x.png\">",
        );

        assert_eq!(
            images(&body, PAGE),
            [
                remote("multishell-remote://h/d.png?a=1&b=2"),
                worktree("docs/d@2x.png"),
                worktree("docs/a b/café.png"),
                worktree("c.png"),
            ]
        );
    }

    #[test]
    fn an_image_that_came_is_in_the_page_and_one_that_did_not_leaves_its_alt_text() {
        let body = for_page(
            "<img alt=\"Logo\" src='logo.png' width=80><img src=\"https://h/gone.png\" alt=\"Gone\">\
             <img src=\"data:image/gif;base64,AA==\">",
        );
        let logo = png("logo");
        let inlined = HashMap::from([(worktree("docs/a b/logo.png"), logo.clone())]);

        assert_eq!(
            rewritten(&body, PAGE, &inlined, None),
            format!(
                "<img alt=\"Logo\" src=\"{}\" width=80><img  alt=\"Gone\">\
                 <img src=\"data:image/gif;base64,AA==\">",
                logo.address()
            )
        );
    }

    #[test]
    fn a_srcset_keeps_the_candidates_that_came_and_goes_where_none_did() {
        let body = "<source srcset=\"a.png, b.png 2x,data:image/png;base64,AA== 3x\">\
                    <source srcset=\"b.png 100w\">";
        let inlined = HashMap::from([(worktree("docs/a b/a.png"), png("a"))]);

        assert_eq!(
            rewritten(body, PAGE, &inlined, None),
            format!(
                "<source srcset=\"{} , data:image/png;base64,AA== 3x\"><source >",
                png("a").address()
            )
        );
    }

    #[test]
    fn images_past_what_a_page_holds_leave_their_alt_text_however_often_one_is_drawn() {
        let third = InlineImage::of(&TypedImage::of_worktree_file(vec![
            1;
            INLINE_IMAGES_LIMIT / 4
        ]));
        let body = "<img src=\"a.png\">".repeat(4);
        let inlined = HashMap::from([(worktree("docs/a b/a.png"), third)]);

        let html = rewritten(&body, PAGE, &inlined, None);

        assert_eq!(html.matches("src=").count(), 2);
        assert!(html.ends_with("<img ><img >"));
    }

    #[test]
    fn a_link_to_the_web_or_within_the_page_stays_and_a_refused_one_is_text() {
        let html = linked(
            "[web](https://example.com/?a=1&b=2) [plain](http://example.com) [part](#usage) \
             [own](README.md#usage) [mail](mailto:a@example.com)\n\n\
             <a href=\"javascript:alert(1)\">x</a> <a href=\"java&#115;cript:alert(1)\">y</a> \
             <a href=\"file:///etc/passwd\">z</a>\n",
            Some("/repo"),
        );

        for expected in [
            "<a href=\"https://example.com/?a=1&amp;b=2\">web</a>",
            "<a href=\"http://example.com/\">plain</a>",
            "<a href=\"#usage\">part</a>",
            "<a href=\"#usage\">own</a>",
            "<a >mail</a>",
            "<a >x</a> <a >y</a> <a >z</a>",
        ] {
            assert!(html.contains(expected), "{expected} in {html}");
        }
    }

    #[test]
    fn a_link_to_a_worktree_file_names_it_on_this_machine_and_is_text_for_another_hosts() {
        let markdown = "[guide](../caf%C3%A9%20guide.md#top)";

        assert!(
            linked(markdown, Some("/my repo"))
                .contains("<a href=\"file:///my%20repo/docs/caf%C3%A9%20guide.md#top\">guide</a>")
        );
        assert!(linked(markdown, None).contains("<a >guide</a>"));
    }
}
