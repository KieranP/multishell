//! What a path or `file:` URL clicked in a pane opens. Whatever runs in the
//! pane wrote it, so docs/design/terminals/links.md lists the kinds that may.

#[cfg(test)]
mod tests;

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

use multishell_core::shared::printed_position::{PrintedPosition, printed_position};
use nix::unistd::User;
use percent_encoding::percent_decode;
use serde::{Deserialize, Serialize};

use super::file_rules::{file_start, link_opens_in_default_application, opens_as_text};
use super::finder_alias::is_finder_alias;
use crate::file_url::{is_this_machine, split_at_path};

const FILE_SCHEME: &str = "file:";

/// What a click on a link naming a file opens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkOpening {
    /// Lines and columns count from one.
    TextFile {
        /// By the name the pane printed, so an editor finds it inside a
        /// workspace opened through a symlink.
        #[serde(with = "multishell_core::shared::wire_path")]
        path: PathBuf,
        #[serde(with = "multishell_core::shared::wire_path")]
        resolved_path: PathBuf,
        line: Option<usize>,
        column: Option<usize>,
    },
    /// A folder, or a file of a listed kind, resolved: the app could judge a
    /// symlink by its own name.
    DefaultApplication {
        #[serde(with = "multishell_core::shared::wire_path")]
        target: PathBuf,
    },
    /// Missing, on another machine, or of a kind that could run something.
    Refused,
}

/// What `link` opens, its relative paths looked for from `directory`.
pub(crate) fn link_opening(link: &str, directory: &Path, home: Option<&Path>) -> LinkOpening {
    opening(link, directory, home).unwrap_or(LinkOpening::Refused)
}

fn opening(link: &str, directory: &Path, home: Option<&Path>) -> Option<LinkOpening> {
    let path = match link.split_at_checked(FILE_SCHEME.len()) {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case(FILE_SCHEME) => file_url_path(rest)?,
        _ => link.as_bytes().to_vec(),
    };
    let found = existing_path(&readings(&path), directory, home)?;
    let resolved = std::fs::canonicalize(&found.path).ok()?;
    let metadata = std::fs::metadata(&resolved).ok()?;
    if metadata.is_dir() {
        let target = (!is_package(&resolved)).then_some(resolved)?;
        return Some(LinkOpening::DefaultApplication { target });
    }
    // `None` too for a device or a pipe, which is never read.
    let start = file_start(&resolved)?;
    if is_finder_alias(&resolved, &start.bytes) {
        return None;
    }
    let name = resolved.file_name()?.to_string_lossy();
    if opens_as_text(&name, &start.bytes, start.is_cut) {
        return Some(LinkOpening::TextFile {
            path: name_for_editor(&found.path, &resolved),
            line: found.position.and_then(|it| it.line),
            column: found.position.and_then(|it| it.column),
            resolved_path: resolved,
        });
    }
    link_opens_in_default_application(&name)
        .then_some(LinkOpening::DefaultApplication { target: resolved })
}

/// The path of a `file:` URL for this machine, `rest` being past its scheme.
fn file_url_path(rest: &str) -> Option<Vec<u8>> {
    if rest.contains(['?', '#']) {
        return None;
    }
    let path = match rest.strip_prefix("//") {
        Some(rest) => {
            let (host, path) = split_at_path(rest.as_bytes());
            is_this_machine(host).then_some(path)?
        }
        None => rest.as_bytes(),
    };
    let path: Vec<u8> = percent_decode(path).collect();
    path.starts_with(b"/").then_some(path)
}

/// One reading of a path as printed.
struct Reading<T> {
    path: T,
    position: Option<PrintedPosition>,
}

/// Every reading of `printed`, the likeliest first: the whole of it, less what
/// a compiler prints after its last name, or less that and `rg`'s match with a slash in it.
fn readings(printed: &[u8]) -> Vec<Reading<&[u8]>> {
    let last_slash = printed.iter().rposition(|&it| it == b'/');
    let last_name = last_slash.map_or(0, |it| it + 1);
    let cut_after = |start: usize| {
        let position = printed_position(printed.get(start..)?)?;
        Some(Reading {
            path: printed.get(..start + position.name_length)?,
            position: Some(position),
        })
    };
    let whole = Reading {
        path: printed,
        position: None,
    };
    [Some(whole), cut_after(last_name), cut_after(0)]
        .into_iter()
        .flatten()
        .collect()
}

/// The first of `readings` on disk: in `directory`, else under its repository's
/// root, where `git diff` names it after an `a/` or a `b/`.
fn existing_path(
    readings: &[Reading<&[u8]>],
    directory: &Path,
    home: Option<&Path>,
) -> Option<Reading<PathBuf>> {
    let names: Vec<Reading<PathBuf>> = readings
        .iter()
        .map(|it| Reading {
            path: expanded(it.path, directory, home),
            position: it.position,
        })
        .collect();
    let first_in = |folder: &Path, names: &[Reading<PathBuf>]| {
        names
            .iter()
            .map(|it| Reading {
                path: folder.join(&it.path),
                position: it.position,
            })
            .find(|it| it.path.exists())
    };
    if let Some(found) = first_in(directory, &names) {
        return Some(found);
    }
    if names.first()?.path.is_absolute() {
        return None;
    }
    let root = repository_root(directory)?;
    let names: Vec<Reading<PathBuf>> = names
        .into_iter()
        .flat_map(|name| {
            let position = name.position;
            let side = without_diff_side(&name.path).map(|path| Reading { path, position });
            [Some(name), side].into_iter().flatten()
        })
        .collect();
    first_in(root, &names)
}

/// The pattern takes any `$NAME/`, but only these two are known here as the
/// pane's shell has them.
fn expanded(name: &[u8], directory: &Path, home: Option<&Path>) -> PathBuf {
    let from =
        |folder: Option<&Path>, prefix: &[u8]| Some(under(folder?, name.strip_prefix(prefix)?));
    from(home, b"$HOME/")
        .or_else(|| from(Some(directory), b"$PWD/"))
        .or_else(|| from(home, b"~/"))
        .or_else(|| in_account_home(name))
        .unwrap_or_else(|| PathBuf::from(OsStr::from_bytes(name)))
}

/// `~deploy/app/log`, in the home of the account named there.
fn in_account_home(name: &[u8]) -> Option<PathBuf> {
    let (account, path) = split_at_path(name.strip_prefix(b"~")?);
    let account = User::from_name(std::str::from_utf8(account).ok()?).ok()??;
    Some(under(&account.dir, path))
}

/// `path` in `folder` however many slashes it begins with, which would root it.
fn under(folder: &Path, path: &[u8]) -> PathBuf {
    let slashes = path.iter().take_while(|it| **it == b'/').count();
    let (_, path) = path.split_at(slashes);
    folder.join(OsStr::from_bytes(path))
}

fn without_diff_side(name: &Path) -> Option<PathBuf> {
    let rest = name.strip_prefix("a").or_else(|_| name.strip_prefix("b"));
    rest.ok().map(Path::to_path_buf)
}

/// A worktree's `.git` is a file and a repository's a folder; either marks it.
fn repository_root(directory: &Path) -> Option<&Path> {
    directory
        .ancestors()
        .find(|folder| folder.join(".git").exists())
}

/// After a symlink, `..` names another file in an editor than it does on disk.
fn name_for_editor(printed: &Path, resolved: &Path) -> PathBuf {
    if printed.components().any(|it| it == Component::ParentDir) {
        return resolved.to_path_buf();
    }
    printed.components().collect()
}

/// A bundle, which can hand its code to whatever opens it: a `.prefPane` to
/// System Settings.
#[cfg(target_os = "macos")]
fn is_package(folder: &Path) -> bool {
    use objc2_foundation::{NSArray, NSNumber, NSString, NSURL};

    let Some(text) = folder.to_str() else {
        return true;
    };
    let url = NSURL::fileURLWithPath(&NSString::from_str(text));
    // Reading Foundation's own constant of this text is unsafe.
    let key = NSString::from_str("NSURLIsPackageKey");
    let values = url.resourceValuesForKeys_error(&NSArray::from_slice(&[&*key]));
    let is_package = values
        .ok()
        .and_then(|values| values.objectForKey(&key))
        .and_then(|value| Some(value.downcast_ref::<NSNumber>()?.as_bool()));
    is_package.unwrap_or(true)
}

#[cfg(not(target_os = "macos"))]
fn is_package(_folder: &Path) -> bool {
    false
}
