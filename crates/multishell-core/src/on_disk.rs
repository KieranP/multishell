//! What is at a path on disk, asked without trusting a single answer: a link
//! may dangle, a folder may hide what is in it, and a write may need to land
//! where a link points rather than over it.

use std::ffi::OsString;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use crate::shared::file_url::normalized;

/// The kernel's MAXSYMLINKS: a longer chain is a loop.
const MAXIMUM_LINK_HOPS: usize = 32;

/// Only where `stat` says nothing is there: a folder that cannot be searched
/// hides the file in it, which an existence check reads as gone. Follows a link.
pub fn is_known_absent(path: &Path) -> bool {
    match fs::metadata(path) {
        Ok(_) => false,
        Err(error) => matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory),
    }
}

/// Whether anything is at this path, a link included, without asking where it
/// leads: what is in the way, not what resolves.
pub fn has_entry_on_disk(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Where a write to this path lands. A link at the end of the path is written
/// through, not over, so a dotfiles repo keeps seeing the file.
pub fn link_target(path: &Path) -> PathBuf {
    let mut current = path.to_path_buf();
    // Followed link by link: resolving the whole path at once hands back a
    // link whose target does not exist yet, and the write would replace it.
    for _ in 0..MAXIMUM_LINK_HOPS {
        let Ok(target) = fs::read_link(&current) else {
            return current;
        };
        let parent = current.parent().unwrap_or(Path::new("/"));
        let directory = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
        current = normalized(&directory.join(target));
    }
    current
}

/// The deepest of this path and its ancestors that is on disk, and the names
/// below it that are not. A link counts as there even where it dangles.
pub fn split_at_deepest_existing(path: &Path) -> (PathBuf, Vec<OsString>) {
    let mut existing = normalized(path);
    let mut unmade = Vec::new();
    while !has_entry_on_disk(&existing) {
        let (Some(parent), Some(name)) = (existing.parent(), existing.file_name()) else {
            break;
        };
        unmade.insert(0, name.to_os_string());
        existing = parent.to_path_buf();
    }
    (existing, unmade)
}

/// Links resolved as far as the path exists, the rest appended; `None` below a
/// link to nothing unless it is kept by name. See Docs/design/settings.md.
pub fn resolved_as_far_as_it_exists(path: &Path, keeping_dangling_links: bool) -> Option<PathBuf> {
    let (mut existing, mut unmade) = split_at_deepest_existing(path);
    loop {
        if let Ok(resolved) = fs::canonicalize(&existing) {
            return Some(unmade.iter().fold(resolved, |path, name| path.join(name)));
        }
        let (Some(parent), Some(name)) = (existing.parent(), existing.file_name()) else {
            return None;
        };
        if !keeping_dangling_links {
            return None;
        }
        unmade.insert(0, name.to_os_string());
        existing = parent.to_path_buf();
    }
}

/// Links followed and `..` resolved, so two spellings of one place compare
/// equal; what does not exist is kept as spelled.
pub fn comparable_path(path: &Path) -> PathBuf {
    resolved_as_far_as_it_exists(path, true).unwrap_or_else(|| normalized(path))
}

/// The names below `base`: empty where this is `base`, `None` where it is not
/// under it. Whole names, so `/a/bc` is not under `/a/b`.
pub fn components_under(path: &Path, base: &Path) -> Option<Vec<OsString>> {
    normalized(path)
        .strip_prefix(normalized(base))
        .ok()
        .map(names)
}

/// The names below `base` once links in both are resolved as far as they
/// exist; `None` unless strictly under it, so a link cannot carry a path out.
pub fn resolved_components_strictly_under(path: &Path, base: &Path) -> Option<Vec<OsString>> {
    let leaf = resolved_as_far_as_it_exists(path, false)?;
    let root = resolved_as_far_as_it_exists(base, false)?;
    let below = names(leaf.strip_prefix(root).ok()?);
    (!below.is_empty()).then_some(below)
}

/// Deletes what is here outright, a folder with everything in it, a link
/// inside removed rather than followed.
pub fn remove_from_disk(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

fn names(path: &Path) -> Vec<OsString> {
    path.components()
        .filter_map(|component| match component {
            Component::Normal(name) => Some(name.to_os_string()),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use multishell_test_support::scratch::{physical_path, scratch_dir};

    use super::*;

    fn os(names: &[&str]) -> Vec<OsString> {
        names.iter().map(OsString::from).collect()
    }

    #[test]
    fn a_dangling_link_is_an_entry_and_a_missing_name_is_not() {
        let root = scratch_dir("entry");
        let link = root.path().join("link");
        symlink(root.path().join("nowhere"), &link).unwrap();

        assert!(has_entry_on_disk(&link));
        assert!(has_entry_on_disk(root.path()));
        assert!(!has_entry_on_disk(&root.path().join("absent")));
    }

    #[test]
    fn only_a_missing_name_is_known_absent_and_a_dangling_link_is_one() {
        let root = scratch_dir("absent");
        let link = root.path().join("link");
        symlink(root.path().join("nowhere"), &link).unwrap();
        fs::write(root.path().join("file"), "x").unwrap();

        assert!(is_known_absent(&root.path().join("missing")));
        assert!(is_known_absent(&root.path().join("file/below")));
        assert!(is_known_absent(&link));
        assert!(!is_known_absent(&root.path().join("file")));
    }

    #[test]
    fn a_file_in_a_folder_that_cannot_be_searched_is_not_known_absent() {
        use std::os::unix::fs::PermissionsExt;

        let root = scratch_dir("unsearchable");
        let locked = root.path().join("locked");
        fs::create_dir(&locked).unwrap();
        fs::write(locked.join("state.json"), "{}").unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();

        let answer = is_known_absent(&locked.join("state.json"));
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!answer);
    }

    #[test]
    fn a_write_through_a_chain_of_links_lands_at_its_end() {
        let root = scratch_dir("link-target");
        let base = physical_path(root.path()).unwrap();
        fs::create_dir(base.join("repo")).unwrap();
        symlink("repo/state.json", base.join("middle")).unwrap();
        symlink(base.join("middle"), base.join("state.json")).unwrap();

        assert_eq!(
            link_target(&base.join("state.json")),
            base.join("repo/state.json")
        );
        assert_eq!(link_target(&base.join("plain")), base.join("plain"));
    }

    #[test]
    fn a_link_loop_stops_rather_than_spinning() {
        let root = scratch_dir("link-loop");
        let base = physical_path(root.path()).unwrap();
        symlink(base.join("b"), base.join("a")).unwrap();
        symlink(base.join("a"), base.join("b")).unwrap();

        let landed = link_target(&base.join("a"));
        assert!(landed == base.join("a") || landed == base.join("b"));
    }

    #[test]
    fn a_path_splits_at_its_deepest_existing_part_a_dangling_link_included() {
        let root = scratch_dir("deepest");
        let link = root.path().join("link");
        symlink(root.path().join("nowhere"), &link).unwrap();

        let (existing, unmade) = split_at_deepest_existing(&root.path().join("a/b"));
        assert_eq!(existing, normalized(root.path()));
        assert_eq!(unmade, os(&["a", "b"]));

        let (existing, unmade) = split_at_deepest_existing(&link.join("c"));
        assert_eq!(existing, normalized(&link));
        assert_eq!(unmade, os(&["c"]));

        assert!(split_at_deepest_existing(root.path()).1.is_empty());
    }

    #[test]
    fn a_path_resolves_as_far_as_it_exists_a_dangling_link_refused_unless_kept() {
        let root = scratch_dir("deepest");
        let resolved_root = physical_path(root.path()).unwrap();
        fs::create_dir(root.path().join("target")).unwrap();
        symlink(root.path().join("target"), root.path().join("link")).unwrap();
        let dangling = root.path().join("dangling");
        symlink(root.path().join("nowhere"), &dangling).unwrap();

        assert_eq!(
            resolved_as_far_as_it_exists(&root.path().join("link/a/b"), false),
            Some(resolved_root.join("target/a/b"))
        );
        assert_eq!(
            resolved_as_far_as_it_exists(&dangling.join("c"), false),
            None
        );
        assert_eq!(
            resolved_as_far_as_it_exists(&dangling.join("c"), true),
            Some(resolved_root.join("dangling/c"))
        );
    }

    #[test]
    fn a_link_and_a_dot_dot_spelling_resolve_to_the_directory_they_name() {
        let root = scratch_dir("resolved-path");
        let target = root.path().join("target");
        fs::create_dir(&target).unwrap();
        let link = root.path().join("link");
        symlink(&target, &link).unwrap();

        assert_eq!(comparable_path(&link), comparable_path(&target));
        assert_eq!(
            comparable_path(&target.join("../target")),
            comparable_path(&target)
        );
        assert_ne!(comparable_path(&link), link);
    }

    #[test]
    fn a_path_is_under_a_base_by_whole_name_only() {
        let base = Path::new("/a/b");
        assert_eq!(
            components_under(Path::new("/a/b/c/d"), base),
            Some(os(&["c", "d"]))
        );
        assert_eq!(components_under(Path::new("/a/b"), base), Some(Vec::new()));
        assert_eq!(components_under(Path::new("/a/bc"), base), None);
        assert_eq!(
            components_under(Path::new("/x"), Path::new("/")),
            Some(os(&["x"]))
        );
    }

    #[test]
    fn a_link_leading_out_of_a_root_is_not_strictly_under_it() {
        let root = scratch_dir("containment");
        let inside = root.path().join("inside");
        fs::create_dir_all(inside.join("a")).unwrap();
        symlink(root.path(), inside.join("out")).unwrap();
        symlink(inside.join("a"), inside.join("here")).unwrap();

        assert_eq!(
            resolved_components_strictly_under(&inside.join("here/b"), &inside),
            Some(os(&["a", "b"]))
        );
        assert_eq!(
            resolved_components_strictly_under(&inside.join("out"), &inside),
            None
        );
        assert_eq!(resolved_components_strictly_under(&inside, &inside), None);
    }

    #[test]
    fn deleting_a_worktree_outright_leaves_what_its_links_point_at() {
        let main = scratch_dir("linked-main");
        let modules = main.path().join("node_modules");
        fs::create_dir(&modules).unwrap();
        fs::write(modules.join("a.js"), "x").unwrap();
        let worktree = scratch_dir("linked-worktree");
        let doomed = worktree.path().join("tree");
        fs::create_dir(&doomed).unwrap();
        symlink(&modules, doomed.join("node_modules")).unwrap();

        remove_from_disk(&doomed).unwrap();

        assert!(!doomed.exists());
        assert!(modules.join("a.js").exists());
    }
}
