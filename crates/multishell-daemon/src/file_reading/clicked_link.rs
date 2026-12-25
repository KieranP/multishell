//! What a path or `file:` URL clicked in a pane opens. Whatever runs in the
//! pane wrote it, so docs/design/terminals/links.md lists the kinds that may.

#[cfg(test)]
mod tests;

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

use percent_encoding::percent_decode;
use serde::{Deserialize, Serialize};

use super::file_rules::{DrawnImages, extension, file_start, is_typed_as_text, opens_as_text};
use super::finder_alias::is_finder_alias;
use crate::file_url::{split_at_path, this_host_name};

const FILE_SCHEME: &str = "file:";

/// What macOS 27.3 types as a kind whose app runs nothing of the file's, beside the images a
/// tab shows. Never a `.jar`, a macro-enabled `.docm`, or what mounts or installs.
const DEFAULT_APPLICATION_EXTENSIONS: [&str; 155] = [
    "3g2",
    "3gp",
    "3gp2",
    "3gpp",
    "7z",
    "aa",
    "aac",
    "aax",
    "ac3",
    "adts",
    "ai",
    "aif",
    "aifc",
    "aiff",
    "amr",
    "asf",
    "au",
    "avcs",
    "avi",
    "bwf",
    "bz",
    "bz2",
    "caf",
    "cdda",
    "cel",
    "dif",
    "dls",
    "doc",
    "docx",
    "drawing",
    "dv",
    "eac3",
    "ec3",
    "efx",
    "f4a",
    "f4b",
    "f4p",
    "f4v",
    "flac",
    "flc",
    "fli",
    "flv",
    "fpx",
    "gz",
    "gzip",
    "heifs",
    "jfx",
    "kar",
    "key",
    "latm",
    "loas",
    "m15",
    "m2ts",
    "m2v",
    "m4a",
    "m4b",
    "m4p",
    "m4r",
    "m4v",
    "m75",
    "mid",
    "midi",
    "minc",
    "mkv",
    "mnc",
    "mov",
    "mp2",
    "mp3",
    "mp4",
    "mpe",
    "mpeg",
    "mpg",
    "mpg4",
    "mpga",
    "mts",
    "mxf",
    "nmbtemplate",
    "numbers",
    "odc",
    "odf",
    "odg",
    "odi",
    "odm",
    "odp",
    "ods",
    "odt",
    "oga",
    "ogg",
    "ogv",
    "omf",
    "opus",
    "orf",
    "ori",
    "otg",
    "oti",
    "otp",
    "ots",
    "ott",
    "pages",
    "pdf",
    "pictclipping",
    "pntg",
    "pot",
    "potx",
    "pps",
    "ppsx",
    "ppt",
    "pptx",
    "psb",
    "pwl",
    "qt",
    "qta",
    "qti",
    "qtif",
    "ra",
    "ram",
    "rm",
    "rmvb",
    "sd2",
    "sdc",
    "sdd",
    "sdp",
    "sdv",
    "sf2",
    "smf",
    "snd",
    "stc",
    "sxc",
    "sxi",
    "tar",
    "tbz",
    "tbz2",
    "tgz",
    "ts",
    "txz",
    "ul",
    "ulaw",
    "ulw",
    "vfw",
    "w64",
    "wav",
    "wave",
    "webm",
    "wm",
    "wma",
    "wmp",
    "wmv",
    "xbm",
    "xls",
    "xlsx",
    "xlt",
    "xltx",
    "xlw",
    "xz",
    "zip",
];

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
    let is_url = link
        .get(..FILE_SCHEME.len())
        .is_some_and(|it| it.eq_ignore_ascii_case(FILE_SCHEME));
    let path = match is_url {
        true => file_url_path(&link[FILE_SCHEME.len()..])?,
        false => link.as_bytes().to_vec(),
    };
    let named = NamedPath::split(&path);
    let found = existing_path(&named, directory, home)?;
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
        let position = found.is_position_dropped.then_some(named.position);
        return Some(LinkOpening::TextFile {
            path: name_for_editor(&found.path, &resolved),
            line: position.flatten().map(|it| it.line),
            column: position.flatten().and_then(|it| it.column),
            resolved_path: resolved,
        });
    }
    opens_outside_a_tab(&name).then_some(LinkOpening::DefaultApplication { target: resolved })
}

fn opens_outside_a_tab(name: &str) -> bool {
    let is_listed = |it: String| DEFAULT_APPLICATION_EXTENSIONS.contains(&it.as_str());
    DrawnImages::OnMacOs.include(name) || extension(name).is_some_and(is_listed)
}

/// Whether a name alone says its file is text, or of a kind a link may open.
pub fn names_a_kind_links_open(name: &str) -> bool {
    opens_outside_a_tab(name) || is_typed_as_text(name)
}

/// The path of a `file:` URL for this machine, `rest` being past its scheme.
fn file_url_path(rest: &str) -> Option<Vec<u8>> {
    if rest.contains(['?', '#']) {
        return None;
    }
    let path = match rest.strip_prefix("//") {
        Some(rest) => {
            let (host, path) = split_at_path(rest.as_bytes());
            is_this_machine(host, &this_host_name()).then_some(path)?
        }
        None => rest.as_bytes(),
    };
    let path: Vec<u8> = percent_decode(path).collect();
    path.starts_with(b"/").then_some(path)
}

/// No host, `localhost`, or this machine's name with its `.local` or without.
fn is_this_machine(host: &[u8], name: &[u8]) -> bool {
    let (host, name) = (host.to_ascii_lowercase(), name.to_ascii_lowercase());
    let is_short_name = name
        .strip_suffix(b".local")
        .is_some_and(|short| short == host);
    host.is_empty() || host == b"localhost" || host == name || is_short_name
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Position {
    line: usize,
    column: Option<usize>,
}

/// A path as printed, and what a compiler's `:12:5` after it reads as.
struct NamedPath<'a> {
    whole: &'a [u8],
    without_position: Option<&'a [u8]>,
    /// `None` too for a number no file has that many lines of.
    position: Option<Position>,
}

impl<'a> NamedPath<'a> {
    /// `rg` follows the line with its match, as in `src/main.rs:12:fn`.
    fn split(whole: &'a [u8]) -> NamedPath<'a> {
        let name_start = whole
            .iter()
            .rposition(|&it| it == b'/')
            .map_or(0, |it| it + 1);
        let split = whole[name_start..]
            .iter()
            .enumerate()
            .filter(|(_, byte)| **byte == b':')
            .find_map(|(colon, _)| {
                let colon = name_start + colon;
                let mut parts = whole[colon + 1..].splitn(2, |&it| it == b':');
                let line = parts.next().filter(|it| is_number(it))?;
                let column = parts.next().filter(|it| is_number(it));
                let position = number(line).map(|line| Position {
                    line,
                    column: column.and_then(number),
                });
                Some((&whole[..colon], position))
            });
        NamedPath {
            whole,
            without_position: split.map(|(path, _)| path),
            position: split.and_then(|(_, position)| position),
        }
    }
}

fn is_number(text: &[u8]) -> bool {
    !text.is_empty() && text.iter().all(u8::is_ascii_digit)
}

/// Lines and columns count from one.
fn number(text: &[u8]) -> Option<usize> {
    std::str::from_utf8(text)
        .ok()?
        .parse()
        .ok()
        .filter(|it| *it > 0)
}

struct FoundPath {
    path: PathBuf,
    is_position_dropped: bool,
}

/// The file on disk `named` means: in `directory`, else under its repository's
/// root, where `git diff` names it after an `a/` or a `b/`.
fn existing_path(
    named: &NamedPath<'_>,
    directory: &Path,
    home: Option<&Path>,
) -> Option<FoundPath> {
    let names: Vec<(PathBuf, bool)> = [(Some(named.whole), false), (named.without_position, true)]
        .into_iter()
        .filter_map(|(name, is_dropped)| Some((expanded(name?, directory, home), is_dropped)))
        .collect();
    let first_in = |folder: &Path, names: &[(PathBuf, bool)]| {
        names
            .iter()
            .map(|(name, is_position_dropped)| FoundPath {
                path: folder.join(name),
                is_position_dropped: *is_position_dropped,
            })
            .find(|found| found.path.exists())
    };
    if let Some(found) = first_in(directory, &names) {
        return Some(found);
    }
    if names.first()?.0.is_absolute() {
        return None;
    }
    let root = repository_root(directory)?;
    let names: Vec<(PathBuf, bool)> = names
        .into_iter()
        .flat_map(|(name, is_dropped)| {
            let side = without_diff_side(&name).map(|it| (it, is_dropped));
            [Some((name, is_dropped)), side].into_iter().flatten()
        })
        .collect();
    first_in(root, &names)
}

/// The pattern takes any `$NAME/`, but only these two are known here as the
/// pane's shell has them.
fn expanded(name: &[u8], directory: &Path, home: Option<&Path>) -> PathBuf {
    let from = |folder: Option<&Path>, prefix: &[u8]| {
        let rest = name.strip_prefix(prefix)?;
        let slashes = rest.iter().take_while(|it| **it == b'/').count();
        Some(folder?.join(OsStr::from_bytes(&rest[slashes..])))
    };
    from(home, b"$HOME/")
        .or_else(|| from(Some(directory), b"$PWD/"))
        .or_else(|| from(home, b"~/"))
        .unwrap_or_else(|| PathBuf::from(OsStr::from_bytes(name)))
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
