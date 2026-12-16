//! Reads what a program named. It may name anything, so a path has to lead to a
//! regular file, and nothing over the storage limit is read.

use std::ffi::OsStr;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use rustix::fs::OFlags;

use super::{Medium, NamedKeys};

/// Kitty's, which a temporary file has to have in its path to be read and deleted.
const TEMPORARY_FILE_MARK: &str = "tty-graphics-protocol";

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Contents {
    pub(super) bytes: Vec<u8>,
    /// The keys for its layout, where that is no longer as the program said.
    pub(super) layout: Option<String>,
}

pub(super) fn read(keys: &NamedKeys, name: &[u8], limit: u64) -> Option<Contents> {
    if name.contains(&0) {
        return None;
    }
    let path = Path::new(OsStr::from_bytes(name));
    let bytes = match keys.medium {
        Medium::File => NamedFile::open(path)?.read(keys, limit)?,
        Medium::TemporaryFile => read_once(path, keys, limit, &temporary_folders())?,
        Medium::SharedMemory => return shared_memory::read(keys, name, limit),
    };
    Some(Contents {
        bytes,
        layout: None,
    })
}

/// As Kitty and Ghostty have them, with symbolic links followed.
fn temporary_folders() -> Vec<PathBuf> {
    ["/tmp".into(), "/dev/shm".into(), std::env::temp_dir()]
        .iter()
        .filter_map(|folder: &PathBuf| folder.canonicalize().ok())
        .collect()
}

fn read_once(path: &Path, keys: &NamedKeys, limit: u64, folders: &[PathBuf]) -> Option<Vec<u8>> {
    let mut file = NamedFile::open(path)?;
    let is_temporary = folders.iter().any(|folder| file.path.starts_with(folder))
        && file.path.to_string_lossy().contains(TEMPORARY_FILE_MARK);
    if !is_temporary {
        return None;
    }
    let contents = file.read(keys, limit);
    file.delete();
    contents
}

struct NamedFile {
    file: File,
    metadata: Metadata,
    /// With every symbolic link followed.
    path: PathBuf,
}

impl NamedFile {
    fn open(path: &Path) -> Option<NamedFile> {
        // Opening a device or a FIFO can itself do something, so look first.
        if !path.is_absolute() || !fs::metadata(path).ok()?.is_file() {
            return None;
        }
        // For one swapped in since: the open must not wait on a FIFO or take a terminal.
        let flags = (OFlags::NONBLOCK | OFlags::NOCTTY).bits();
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(flags.cast_signed())
            .open(path)
            .ok()?;
        let metadata = file.metadata().ok()?;
        let opened = NamedFile {
            path: path.canonicalize().ok()?,
            file,
            metadata,
        };
        let is_readable = opened.metadata.is_file()
            && opened.is_still_at_its_path()
            && !is_of_the_system(&opened.path);
        is_readable.then_some(opened)
    }

    fn is_still_at_its_path(&self) -> bool {
        fs::symlink_metadata(&self.path).is_ok_and(|there| {
            (there.dev(), there.ino()) == (self.metadata.dev(), self.metadata.ino())
        })
    }

    fn read(&mut self, keys: &NamedKeys, limit: u64) -> Option<Vec<u8>> {
        let available = self.metadata.len().checked_sub(keys.offset)?;
        let length = keys.length.unwrap_or(available);
        if length > available || length > limit {
            return None;
        }
        self.file.seek(SeekFrom::Start(keys.offset)).ok()?;
        let mut contents = Vec::new();
        let mut reader = (&self.file).take(length);
        let count = reader.read_to_end(&mut contents).ok()?;
        (count as u64 == length).then_some(contents)
    }

    fn delete(&self) {
        if self.is_still_at_its_path() {
            let _left_behind = fs::remove_file(&self.path);
        }
    }
}

/// Where a file can be the kernel's answer to being read, as Kitty has it.
fn is_of_the_system(path: &Path) -> bool {
    path.starts_with("/proc")
        || path.starts_with("/sys")
        || (path.starts_with("/dev") && !path.starts_with("/dev/shm"))
}

/// On Linux shared memory is a file, so it is read as one, which cannot fault
/// as mapped memory does where its owner cuts it short.
#[cfg(target_os = "linux")]
mod shared_memory {
    use super::*;

    const FOLDER: &str = "/dev/shm";

    pub(super) fn read(keys: &NamedKeys, name: &[u8], limit: u64) -> Option<Contents> {
        let name = name.strip_prefix(b"/").unwrap_or(name);
        if name.is_empty() || name.contains(&b'/') {
            return None;
        }
        let path = Path::new(FOLDER).join(OsStr::from_bytes(name));
        if fs::symlink_metadata(&path).ok()?.is_symlink() {
            return None;
        }
        let mut file = NamedFile::open(&path)?;
        let bytes = file.read(keys, limit);
        file.delete();
        Some(Contents {
            bytes: bytes?,
            layout: None,
        })
    }
}

/// Darwin's shared memory can only be mapped, and no safe call does that. A
/// terminal of libghostty's does, with its size checked, so one is made to.
#[cfg(not(target_os = "linux"))]
mod shared_memory {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use libghostty_vt::Terminal;
    use libghostty_vt::kitty::graphics::ImageFormat;
    use rustix::fs::Mode;
    use rustix::param::page_size;
    use rustix::shm;

    use super::super::is_of_layout;
    use super::*;

    pub(super) fn read(keys: &NamedKeys, name: &[u8], limit: u64) -> Option<Contents> {
        if !is_within(keys, name, limit) {
            let _left_behind = shm::unlink(name);
            return None;
        }
        let mut reader = Terminal::new(1, 1).ok()?;
        reader
            .set_kitty_image_storage_limit(Some(limit))
            .and_then(|reader| reader.set_kitty_image_from_shared_mem_allowed(true))
            .ok()?;
        let mut command = format!("\x1b_Ga=t,i=1,t=s,O={}", keys.offset);
        for (key, value) in keys.others.iter().filter(|(key, _)| is_of_layout(*key)) {
            command.push_str(&format!(",{key}={value}"));
        }
        if let Some(length) = keys.length {
            command.push_str(&format!(",S={length}"));
        }
        command.push_str(&format!(";{}\x1b\\", STANDARD.encode(name)));
        reader.vt_write(command.as_bytes());
        let graphics = reader.kitty_graphics().ok()?;
        let image = graphics.image(1)?;
        let bits = match image.format().ok()? {
            ImageFormat::Rgb => 24,
            ImageFormat::Rgba => 32,
            _ => return None,
        };
        let (width, height) = (image.width().ok()?, image.height().ok()?);
        Some(Contents {
            bytes: image.data().ok()??.to_vec(),
            layout: Some(format!("f={bits},s={width},v={height}")),
        })
    }

    /// libghostty copies up to 400 MB before it looks at the limit.
    fn is_within(keys: &NamedKeys, name: &[u8], limit: u64) -> bool {
        let Ok(memory) = shm::open(name, shm::OFlags::RDONLY, Mode::empty()) else {
            return false;
        };
        let size = rustix::fs::fstat(&memory).map_or(0, |status| status.st_size);
        let available = u64::try_from(size).unwrap_or(0);
        // The kernel rounds the size up to whole pages.
        let slack = if keys.length.is_some() {
            0
        } else {
            page_size() as u64
        };
        let asked = keys.length.unwrap_or(available.saturating_sub(keys.offset));
        asked <= limit.saturating_add(slack)
    }
}

#[cfg(test)]
mod tests;
