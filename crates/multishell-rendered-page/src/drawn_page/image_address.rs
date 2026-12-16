use percent_encoding::percent_decode_str;
use url::Url;

use crate::remote_images::REMOTE_IMAGE_PREFIX;

/// A worktree file's page has this for its address, so a path it names resolves from its own
/// folder and `/` from the worktree's root, never past it.
const WORKTREE_ROOT: &str = "multishell-file://worktree/";

/// An image a page draws that is not written into the page itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageAddress {
    /// Its path from the worktree's root. Where a link at it leads is the reader's to check.
    Worktree(String),
    /// For `RemoteImages::fetch`.
    Remote(String),
}

impl ImageAddress {
    /// `None` for an address a page may not load from.
    pub(super) fn of(url: &Url) -> Option<Self> {
        let address = url.as_str();
        if address.starts_with(REMOTE_IMAGE_PREFIX) {
            return Some(Self::Remote(address.to_owned()));
        }
        let written = address.strip_prefix(WORKTREE_ROOT)?;
        let path_end = written.find(['?', '#']).unwrap_or(written.len());
        let path = percent_decode_str(&written[..path_end])
            .decode_utf8()
            .ok()?;
        let stays_inside = !path.contains('\0')
            && path
                .split('/')
                .all(|part| !part.is_empty() && part != "." && part != "..");
        stays_inside.then(|| Self::Worktree(path.into_owned()))
    }
}

/// The address of the page of the file at `path`, from the worktree's root.
pub(super) fn of_page(path: &str) -> String {
    let mut address = WORKTREE_ROOT.to_owned();
    if let Ok(mut url) = Url::parse(WORKTREE_ROOT) {
        if let Ok(mut parts) = url.path_segments_mut() {
            parts.pop_if_empty().extend(path.split('/'));
        }
        address = url.into();
    }
    address
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(page: &str, written: &str) -> Option<ImageAddress> {
        ImageAddress::of(&Url::parse(&of_page(page)).unwrap().join(written).unwrap())
    }

    fn worktree(path: &str) -> Option<ImageAddress> {
        Some(ImageAddress::Worktree(path.to_owned()))
    }

    #[test]
    fn a_path_resolves_from_the_files_folder_and_a_slash_from_the_worktrees_root() {
        let page = "docs/a b/notes#1?.md";

        assert_eq!(named(page, "flow.png"), worktree("docs/a b/flow.png"));
        assert_eq!(named(page, "../flow.png"), worktree("docs/flow.png"));
        assert_eq!(named(page, "/art/logo.png"), worktree("art/logo.png"));
        assert_eq!(
            named(page, "caf%C3%A9%20%231.png?raw=true#x"),
            worktree("docs/a b/café #1.png")
        );
    }

    #[test]
    fn no_path_climbs_past_the_worktrees_root() {
        assert_eq!(
            named("README.md", "../../../etc/passwd"),
            worktree("etc/passwd")
        );
        for climbing in [
            "a/..%2F..%2Fetc",
            "a/%2e%2e%2f%2e%2e%2fetc",
            "%2Fetc",
            "a%00b",
        ] {
            assert_eq!(named("README.md", climbing), None, "{climbing}");
        }
    }

    #[test]
    fn a_remote_image_keeps_the_address_the_client_takes() {
        let address = "multishell-remote://img.example.com/a.png?style=flat";

        assert_eq!(
            named("README.md", address),
            Some(ImageAddress::Remote(address.to_owned()))
        );
    }

    #[test]
    fn any_other_address_is_refused() {
        for address in [
            "https://img.example.com/a.png",
            "http://127.0.0.1/a.png",
            "file:///etc/passwd",
            "multishell-file://elsewhere/a.png",
            "ftp://example.com/a.png",
            "about:blank",
        ] {
            assert_eq!(named("README.md", address), None, "{address}");
        }
    }
}
