//! Where a file that will not read is set aside: stamped beside it, and
//! numbered where one was already set aside that second, so none replaces
//! another.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::on_disk::has_entry_on_disk;

const SECONDS_PER_DAY: u64 = 86_400;

pub(crate) fn backup_path(file: &Path) -> PathBuf {
    backup_path_at(file, SystemTime::now())
}

fn backup_path_at(file: &Path, now: SystemTime) -> PathBuf {
    let stamp = file_name_stamp(now);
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

/// ISO 8601 in UTC to the second, as Foundation's formatter wrote it, with
/// `-` for `:`, which Finder shows as `/`.
fn file_name_stamp(moment: SystemTime) -> String {
    let seconds = moment
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let (year, month, day) = civil_date(seconds / SECONDS_PER_DAY);
    let time = seconds % SECONDS_PER_DAY;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}-{:02}-{:02}Z",
        time / 3600,
        time % 3600 / 60,
        time % 60
    )
}

/// The Gregorian date `days` after 1970-01-01, by Howard Hinnant's
/// `civil_from_days`.
fn civil_date(days: u64) -> (u64, u64, u64) {
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Duration;

    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    #[test]
    fn a_backup_is_stamped_in_utc_with_dashes_for_colons() {
        let moment = UNIX_EPOCH + Duration::from_secs(1_765_370_096);
        assert_eq!(file_name_stamp(moment), "2025-12-10T12-34-56Z");
        assert_eq!(file_name_stamp(UNIX_EPOCH), "1970-01-01T00-00-00Z");
        let leap_day = UNIX_EPOCH + Duration::from_secs(951_782_400);
        assert_eq!(file_name_stamp(leap_day), "2000-02-29T00-00-00Z");
    }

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
