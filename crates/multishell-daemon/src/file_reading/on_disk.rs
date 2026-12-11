//! A worktree's file as it stands on disk, read only inside the worktree and
//! within a size cap. Blocking: callers run it on `spawn_blocking`.

use std::io::{self, Read};
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

/// A file tab's file on disk.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FileOnDisk {
    Bytes(Vec<u8>),
    /// Gone, no longer a regular file or a link, or reached through a link
    /// leading out of the worktree, which git does not follow either.
    Gone,
    TooLarge(u64),
    /// There, but the read failed: no permission, or no descriptor left.
    Unreadable,
}

impl FileOnDisk {
    pub(crate) fn read(path: &str, worktree: &Path, size_limit: u64) -> FileOnDisk {
        let full = worktree.join(path);
        // git keeps a link as the path it holds and diffs that, wherever it leads.
        if let Ok(held) = std::fs::read_link(&full) {
            let folder = Path::new(path).parent().filter(|it| *it != Path::new(""));
            let is_folder_inside = folder
                .is_none_or(|folder| link_target(&folder.to_string_lossy(), worktree).is_some());
            return match is_folder_inside {
                true => FileOnDisk::Bytes(held.as_os_str().as_bytes().to_vec()),
                false => FileOnDisk::Gone,
            };
        }
        if link_target(path, worktree).is_none() {
            return FileOnDisk::Gone;
        }
        let metadata = match std::fs::metadata(&full) {
            Ok(metadata) => metadata,
            Err(error) => return gone_or_unreadable(&error),
        };
        if !metadata.is_file() {
            return FileOnDisk::Gone;
        }
        if metadata.len() > size_limit {
            return FileOnDisk::TooLarge(metadata.len());
        }
        let file = match std::fs::File::open(&full) {
            Ok(file) => file,
            Err(error) => return gone_or_unreadable(&error),
        };
        // One byte past the cap tells a file grown since the stat.
        let mut bytes = Vec::new();
        match file.take(size_limit + 1).read_to_end(&mut bytes) {
            Ok(read) if read as u64 > size_limit => FileOnDisk::TooLarge(read as u64),
            Ok(_) => FileOnDisk::Bytes(bytes),
            Err(error) => gone_or_unreadable(&error),
        }
    }
}

/// Only a missing file is gone; any other failure says nothing of whether it is.
fn gone_or_unreadable(error: &io::Error) -> FileOnDisk {
    let is_missing =
        error.kind() == io::ErrorKind::NotFound || error.raw_os_error() == Some(libc::ENOTDIR);
    match is_missing {
        true => FileOnDisk::Gone,
        false => FileOnDisk::Unreadable,
    }
}

/// Where a path in a worktree leads once its links are followed, relative to
/// the worktree; `None` where a link along it leads out or to nothing. A path
/// with no link along it is itself, as git reads no path past a link.
pub(crate) fn link_target(path: &str, worktree: &Path) -> Option<String> {
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    if parts.is_empty() || parts.iter().any(|part| matches!(*part, "." | "..")) {
        return None;
    }
    let top = worktree.canonicalize().ok()?;
    let mut has_link = false;
    let mut walked = worktree.to_path_buf();
    // The deepest part on disk resolves through `realpath`; what is missing below it is appended.
    let mut resolved = top.clone();
    let mut is_missing = false;
    for part in &parts {
        walked.push(part);
        if is_missing {
            resolved.push(part);
            continue;
        }
        match std::fs::symlink_metadata(&walked) {
            Ok(metadata) => {
                has_link |= metadata.file_type().is_symlink();
                resolved = walked.canonicalize().ok()?;
            }
            Err(_) => {
                is_missing = true;
                resolved.push(part);
            }
        }
    }
    let inside = resolved.strip_prefix(&top).ok()?;
    if inside.as_os_str().is_empty() {
        return None;
    }
    if !has_link {
        return Some(path.to_owned());
    }
    let parts: Vec<String> = inside
        .components()
        .map(|part| match part {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Option<_>>()?;
    Some(parts.join("/"))
}

/// Whether the disk spells `path`'s folders and name as given; one that ignores
/// case opens `foo.txt` for `Foo.txt`. Unknown reads as spelled so.
pub(crate) fn is_spelled_as_given(path: &str, worktree: &Path) -> bool {
    let Ok(canonical) = worktree.join(path).canonicalize() else {
        return true;
    };
    let wanted: Vec<&str> = path.split('/').filter(|it| !it.is_empty()).collect();
    let spelled: Vec<String> = canonical
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    spelled.len() >= wanted.len() && spelled[spelled.len() - wanted.len()..] == wanted[..]
}

/// Which repository a worktree's file belongs to: the worktree's, or a
/// submodule or nested repository git in the worktree will not diff into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RepositoryLocation {
    pub(crate) directory: PathBuf,
    /// Relative to `directory`.
    pub(crate) path: String,
}

impl RepositoryLocation {
    /// The innermost folder above the file holding a `.git`, the worktree's
    /// own top left out.
    pub(crate) fn innermost(path: &str, worktree: &Path) -> RepositoryLocation {
        let parts: Vec<&str> = path.split('/').filter(|it| !it.is_empty()).collect();
        for depth in (1..parts.len()).rev() {
            let folder = worktree.join(parts[..depth].join("/"));
            if folder.join(".git").exists() {
                return RepositoryLocation {
                    directory: folder,
                    path: parts[depth..].join("/"),
                };
            }
        }
        RepositoryLocation {
            directory: worktree.to_path_buf(),
            path: path.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    fn worktree() -> (tempfile::TempDir, PathBuf) {
        let scratch = tempfile::tempdir().unwrap();
        let top = scratch.path().canonicalize().unwrap().join("tree");
        std::fs::create_dir_all(top.join("src")).unwrap();
        std::fs::write(top.join("src/a.txt"), "a\n").unwrap();
        (scratch, top)
    }

    #[test]
    fn a_path_with_no_link_is_itself_and_one_through_a_folder_link_is_its_real_path() {
        let (_scratch, top) = worktree();
        symlink(top.join("src"), top.join("linked")).unwrap();

        assert_eq!(link_target("src/a.txt", &top).as_deref(), Some("src/a.txt"));
        assert_eq!(
            link_target("linked/a.txt", &top).as_deref(),
            Some("src/a.txt")
        );
        assert_eq!(
            link_target("src/new.txt", &top).as_deref(),
            Some("src/new.txt")
        );
    }

    #[test]
    fn a_link_leading_out_or_to_nothing_leads_nowhere() {
        let (scratch, top) = worktree();
        std::fs::write(scratch.path().join("secret"), "s").unwrap();
        symlink(scratch.path().join("secret"), top.join("out")).unwrap();
        symlink(top.join("nothing"), top.join("dangling")).unwrap();

        assert_eq!(link_target("out", &top), None);
        assert_eq!(link_target("dangling/a.txt", &top), None);
        assert_eq!(link_target("../secret", &top), None);
    }

    #[test]
    fn a_file_under_a_folder_link_leading_out_reads_as_gone() {
        let (scratch, top) = worktree();
        std::fs::create_dir(scratch.path().join("outside")).unwrap();
        std::fs::write(scratch.path().join("outside/a.txt"), "outside\n").unwrap();
        std::fs::remove_dir_all(top.join("src")).unwrap();
        symlink(scratch.path().join("outside"), top.join("src")).unwrap();

        assert_eq!(FileOnDisk::read("src/a.txt", &top, 100), FileOnDisk::Gone);
    }

    #[test]
    fn a_link_reads_as_the_path_it_holds_and_a_file_past_the_cap_is_too_large() {
        let (_scratch, top) = worktree();
        symlink("src/a.txt", top.join("held")).unwrap();

        assert_eq!(
            FileOnDisk::read("held", &top, 100),
            FileOnDisk::Bytes(b"src/a.txt".to_vec())
        );
        assert_eq!(
            FileOnDisk::read("src/a.txt", &top, 1),
            FileOnDisk::TooLarge(2)
        );
        assert_eq!(FileOnDisk::read("src/none", &top, 100), FileOnDisk::Gone);
    }

    #[test]
    fn a_file_in_a_nested_repository_belongs_to_it() {
        let (_scratch, top) = worktree();
        std::fs::create_dir_all(top.join("vendor/lib/.git")).unwrap();

        assert_eq!(
            RepositoryLocation::innermost("vendor/lib/x/y.c", &top),
            RepositoryLocation {
                directory: top.join("vendor/lib"),
                path: "x/y.c".to_owned()
            }
        );
        assert_eq!(
            RepositoryLocation::innermost("src/a.txt", &top).directory,
            top
        );
    }
}
