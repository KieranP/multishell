//! Where a file that will not read is set aside: stamped beside it, and numbered where one
//! was set aside that second, so none replaces another.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::on_disk::has_entry_on_disk;
use crate::shared::utc_time::UtcTime;

pub(crate) fn backup_path(file: &Path) -> PathBuf {
    backup_path_at(file, SystemTime::now())
}

fn backup_path_at(file: &Path, now: SystemTime) -> PathBuf {
    let stamp = UtcTime::from_system_time(now).file_name_stamp();
    let stem = file.with_extension("");
    let named = |suffix: &str| {
        let mut name = stem.clone().into_os_string();
        name.push(format!(".{stamp}{suffix}.broken.json"));
        PathBuf::from(name)
    };
    let mut backup = named("");
    let mut copy = 2;
    while has_entry_on_disk(&backup) {
        backup = named(&format!("-{copy}"));
        copy += 1;
    }
    backup
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{Duration, UNIX_EPOCH};

    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    #[test]
    fn a_second_backup_in_the_same_second_is_numbered_rather_than_replacing_the_first() {
        let root = scratch_dir("backup");
        let file = root.path().join("state.debug.json");
        let moment = UNIX_EPOCH + Duration::from_secs(1_765_370_096);

        let first = backup_path_at(&file, moment);
        fs::write(&first, "a").unwrap();
        let second = backup_path_at(&file, moment);

        assert_eq!(
            first,
            root.path()
                .join("state.debug.2025-12-10T12-34-56Z.broken.json")
        );
        assert_eq!(
            second,
            root.path()
                .join("state.debug.2025-12-10T12-34-56Z-2.broken.json")
        );
    }
}
