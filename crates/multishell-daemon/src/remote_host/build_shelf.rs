//! The builds of `multishell` this app can copy to a host, one per system,
//! each named on the host by a digest of its bytes.

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use multishell_core::shared::hex_digest::sha256_hex;

/// Hex digits of the digest a build's folder on a host is named by.
const BUILD_ID_LENGTH: usize = 16;

/// A host's system as `uname -s` and `uname -m` name it, in Rust's words.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct HostSystem {
    os: String,
    arch: String,
}

impl HostSystem {
    pub(super) fn this_machine() -> HostSystem {
        HostSystem {
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
        }
    }

    /// `Darwin` is macOS's kernel, and macOS says `arm64` where Linux says `aarch64`.
    pub(super) fn from_uname(kernel: &str, machine: &str) -> HostSystem {
        let os = match kernel.trim() {
            "Darwin" => "macos".to_owned(),
            other => other.to_lowercase(),
        };
        let arch = match machine.trim() {
            "arm64" => "aarch64".to_owned(),
            "amd64" => "x86_64".to_owned(),
            other => other.to_owned(),
        };
        HostSystem { os, arch }
    }
}

impl std::fmt::Display for HostSystem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}-{}", self.os, self.arch)
    }
}

/// Where the builds are: a folder holding `multishell-<os>-<arch>`, and this
/// machine's own helper for a host like it that the folder has none for.
#[derive(Clone, Debug, Default)]
pub struct BuildShelf {
    own: Option<PathBuf>,
    folder: Option<PathBuf>,
    ids: Arc<Mutex<HashMap<PathBuf, KnownId>>>,
}

#[derive(Clone, Debug)]
struct KnownId {
    length: u64,
    modified: SystemTime,
    id: String,
}

/// A build found for a host, and the name its folder there takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Build {
    pub(super) file: PathBuf,
    pub(super) id: String,
    pub(super) length: u64,
}

impl BuildShelf {
    pub fn new(own: Option<PathBuf>, folder: Option<PathBuf>) -> BuildShelf {
        BuildShelf {
            own,
            folder,
            ids: Arc::default(),
        }
    }

    fn file_for(&self, system: &HostSystem) -> Option<PathBuf> {
        // On Linux the helper needs a glibc as new as its builder's, the named one none.
        let named = self
            .folder
            .as_ref()
            .map(|folder| folder.join(format!("multishell-{system}")));
        let own = self
            .own
            .clone()
            .filter(|_| *system == HostSystem::this_machine());
        named.into_iter().chain(own).find(|file| file.is_file())
    }

    /// The build for `system` and its id, read once per change to the file.
    pub(super) fn build_for(&self, system: &HostSystem) -> io::Result<Option<Build>> {
        let Some(file) = self.file_for(system) else {
            return Ok(None);
        };
        let metadata = std::fs::metadata(&file)?;
        let (length, modified) = (metadata.len(), metadata.modified()?);
        let known = self
            .ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&file)
            .filter(|known| known.length == length && known.modified == modified)
            .map(|known| known.id.clone());
        let id = match known {
            Some(id) => id,
            None => {
                let id = build_id(&std::fs::read(&file)?);
                self.ids
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(
                        file.clone(),
                        KnownId {
                            length,
                            modified,
                            id: id.clone(),
                        },
                    );
                id
            }
        };
        Ok(Some(Build { file, id, length }))
    }
}

/// The start of the SHA-256 of the build's bytes: any rebuild is a new name,
/// so a host never runs a build other than the app's own.
pub(super) fn build_id(bytes: &[u8]) -> String {
    let mut id = sha256_hex(bytes);
    id.truncate(BUILD_ID_LENGTH);
    id
}

/// Whether `text` could name a build's folder on a host.
pub(crate) fn is_build_id(text: &str) -> bool {
    text.len() == BUILD_ID_LENGTH && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    #[test]
    fn uname_words_become_rusts_names_for_the_system() {
        let mac = HostSystem::from_uname("Darwin\n", "arm64\n");
        assert_eq!(mac.to_string(), "macos-aarch64");
        let linux = HostSystem::from_uname("Linux", "x86_64");
        assert_eq!(linux.to_string(), "linux-x86_64");
    }

    #[test]
    fn a_host_gets_the_build_named_for_its_system_and_one_like_this_machine_its_own_failing_that() {
        let scratch = scratch_dir("shelf");
        let own = scratch.path().join("multishell-cli");
        std::fs::write(&own, b"own").unwrap();
        let other = HostSystem {
            os: "plan9".to_owned(),
            arch: "mips".to_owned(),
        };
        let named = scratch.path().join("multishell-plan9-mips");
        std::fs::write(&named, b"other").unwrap();
        let shelf = BuildShelf::new(Some(own.clone()), Some(scratch.path().to_owned()));

        assert_eq!(shelf.file_for(&HostSystem::this_machine()), Some(own));
        assert_eq!(shelf.file_for(&other), Some(named));
        let this_machine = HostSystem::this_machine();
        let runs_anywhere = scratch.path().join(format!("multishell-{this_machine}"));
        std::fs::write(&runs_anywhere, b"static").unwrap();
        assert_eq!(shelf.file_for(&this_machine), Some(runs_anywhere));
        let missing = HostSystem {
            os: "haiku".to_owned(),
            arch: "x86".to_owned(),
        };
        assert_eq!(shelf.file_for(&missing), None);
    }

    #[test]
    fn a_build_is_named_by_its_bytes_and_a_rebuild_gets_a_new_name() {
        let scratch = scratch_dir("shelf");
        let own = scratch.path().join("multishell-cli");
        std::fs::write(&own, b"first").unwrap();
        let shelf = BuildShelf::new(Some(own.clone()), None);
        let this = HostSystem::this_machine();

        let first = shelf.build_for(&this).unwrap().unwrap();
        std::fs::write(&own, b"second build").unwrap();
        let second = shelf.build_for(&this).unwrap().unwrap();

        assert!(is_build_id(&first.id), "{}", first.id);
        assert_eq!(first.id, build_id(b"first"));
        assert_ne!(first.id, second.id);
    }
}
