use percent_encoding::percent_decode_str;
use url::{Position, Url};

/// A worktree file's page has an address of this scheme, so a path it names resolves from its own
/// folder and `/` from the worktree's root, never past it.
pub(crate) const WORKTREE_SCHEME: &str = "multishell-file";
const WORKTREE_HOST: &str = "worktree";

/// The address of the page of the file at `path`, from the worktree's root.
pub fn page_address(path: &str) -> Option<Url> {
    let mut address = Url::parse(&format!("{WORKTREE_SCHEME}://{WORKTREE_HOST}/")).ok()?;
    address
        .path_segments_mut()
        .ok()?
        .pop_if_empty()
        .extend(path.split('/'));
    Some(address)
}

/// The path from the worktree's root of the file at `address`, unescaped and without its query.
/// `None` for an address of none inside. Where a link at the path leads is the reader's to check.
pub(crate) fn worktree_path(address: &Url) -> Option<String> {
    let authority = &address[Position::BeforeUsername..Position::BeforePath];
    if address.scheme() != WORKTREE_SCHEME || authority != WORKTREE_HOST {
        return None;
    }
    let written = address.path().strip_prefix('/')?;
    let path = percent_decode_str(written).decode_utf8().ok()?;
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
        worktree_path(&page_address(page).unwrap().join(written).unwrap())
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
            "multishell-file://worktree:80/a.png",
            "multishell-file://user@worktree/a.png",
            "multishell-file:/a.png",
            "about:blank",
        ] {
            let parsed = Url::parse(address).unwrap();
            assert_eq!(worktree_path(&parsed), None, "{address}");
        }
    }
}
