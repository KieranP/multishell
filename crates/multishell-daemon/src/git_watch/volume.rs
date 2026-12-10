//! Whether a folder sits on a volume another machine writes to, whose changes
//! no file event reports: FSEvents and inotify see only this machine's writes.

use std::path::Path;

/// `false` where the volume cannot be read, as the watcher then covers it.
pub(crate) fn is_on_shared_volume(folder: &Path) -> bool {
    rustix::fs::statfs(folder).is_ok_and(|volume| is_shared(&volume))
}

#[cfg(target_os = "macos")]
fn is_shared(volume: &rustix::fs::StatFs) -> bool {
    volume.f_flags & u32::try_from(libc::MNT_LOCAL).unwrap_or(0) == 0
}

/// NFS, SMB, CIFS, SMB2, 9P (a virtual machine's host folders) and FUSE
/// (sshfs and kin), by their `f_type`.
#[cfg(target_os = "linux")]
const SHARED_FILE_SYSTEMS: [i64; 6] = [
    0x6969,
    0x517B,
    0xFF53_4D42,
    0xFE53_4D42,
    0x0102_1997,
    0x6573_5546,
];

#[cfg(target_os = "linux")]
fn is_shared(volume: &rustix::fs::StatFs) -> bool {
    #[allow(clippy::useless_conversion, reason = "f_type is i32 on some targets")]
    let kind = i64::from(volume.f_type);
    SHARED_FILE_SYSTEMS.contains(&kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scratch_folder_on_the_local_disk_is_not_shared() {
        let scratch = multishell_test_support::scratch::scratch_dir("volume");
        assert!(!is_on_shared_volume(scratch.path()));
    }
}
