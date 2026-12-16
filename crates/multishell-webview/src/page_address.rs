use percent_encoding::percent_decode_str;
use url::Url;

/// A worktree file's page has this for its address, so a path it names resolves from its own
/// folder and `/` from the worktree's root, never past it.
pub(crate) const WORKTREE_ROOT: &str = "multishell-file://worktree/";

/// The address of the page of the file at `path`, from the worktree's root.
pub fn page_address(path: &str) -> String {
    let mut address = WORKTREE_ROOT.to_owned();
    if let Ok(mut url) = Url::parse(WORKTREE_ROOT) {
        if let Ok(mut parts) = url.path_segments_mut() {
            parts.pop_if_empty().extend(path.split('/'));
        }
        address = url.into();
    }
    address
}

/// The path from the worktree's root of the file at `address`, unescaped and without its query.
/// `None` for an address of none inside. Where a link at the path leads is the reader's to check.
pub fn worktree_path(address: &str) -> Option<String> {
    let url = Url::parse(address).ok()?;
    let written = url.as_str().strip_prefix(WORKTREE_ROOT)?;
    let path_end = written.find(['?', '#']).unwrap_or(written.len());
    let path = percent_decode_str(&written[..path_end])
        .decode_utf8()
        .ok()?;
    let stays_inside = !path.contains('\0')
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..");
    stays_inside.then(|| path.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(page: &str, written: &str) -> Option<String> {
        let page = Url::parse(&page_address(page)).unwrap();
        worktree_path(page.join(written).unwrap().as_str())
    }

    #[test]
    fn a_path_resolves_from_the_files_folder_and_a_slash_from_the_worktrees_root() {
        for (written, path) in [
            ("flow.png", "docs/a b/flow.png"),
            ("../flow.png", "docs/flow.png"),
            ("/art/logo.png", "art/logo.png"),
            ("caf%C3%A9%20%231.png?raw=true#x", "docs/a b/café #1.png"),
        ] {
            let named = named("docs/a b/notes#1?.md", written);
            assert_eq!(named.as_deref(), Some(path));
        }
    }

    #[test]
    fn no_path_climbs_past_the_worktrees_root() {
        let climbed = named("README.md", "../../../etc/passwd");
        assert_eq!(climbed.as_deref(), Some("etc/passwd"));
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
    fn an_address_outside_the_worktrees_scheme_names_no_file() {
        for address in [
            "multishell-remote://img.example.com/a.png",
            "https://img.example.com/a.png",
            "file:///etc/passwd",
            "multishell-file://elsewhere/a.png",
            "about:blank",
            "not an address",
        ] {
            assert_eq!(worktree_path(address), None, "{address}");
        }
    }
}
