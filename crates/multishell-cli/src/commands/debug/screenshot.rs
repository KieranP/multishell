//! `debug screenshot`: the file is written here, so the app never writes a path a
//! request names.

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use multishell_core::shared::system_words::system_words;
use multishell_daemon::control::{ControlRefusal, ControlRequest};

use crate::Environment;
use crate::arguments::{absolute_path, positionals};
use crate::command_options::CommandOptions;
use crate::control::{output, refused};
use crate::json_output::print_json;
use crate::outcome::{Failure, Outcome, UsageError};

/// /tmp is shared, so a name already there is passed over; past this many the
/// write gives up.
const MOST_NAME_ATTEMPTS: u32 = 100;

pub(super) fn run_screenshot(arguments: &[String], environment: &Environment) -> Outcome {
    let (words, option_words) = positionals(arguments);
    if words.len() > 1 {
        return Err(UsageError::new("debug screenshot takes one FILE at most").into());
    }
    let options = CommandOptions::parse(&option_words, &["pane"], &["settings"])?;
    if options.has("settings") && options.get("pane").is_some() {
        let both = "debug screenshot takes --pane or --settings, not both";
        return Err(UsageError::new(both).into());
    }
    let pane = options.tab_or_pane_id("pane")?;
    let request = if options.has("settings") {
        ControlRequest::SettingsScreenshot {}
    } else {
        ControlRequest::Screenshot { pane }
    };
    let encoded = output(&request, environment)?.unwrap_or_default();
    let image = STANDARD
        .decode(encoded.trim())
        .ok()
        .filter(|image| !image.is_empty())
        .ok_or_else(|| refused(&ControlRefusal::ScreenshotFailed {}))?;
    let file = words.first().map(|path| absolute_path(path));
    let written =
        write_screenshot(&image, file.as_deref(), SystemTime::now()).map_err(|error| {
            Failure::Said(format!("writing the screenshot: {}", system_words(&error)))
        })?;
    print_json(&serde_json::json!({ "path": written.display().to_string() }))
}

/// `None` is a new file under /tmp, named for `now`.
fn write_screenshot(image: &[u8], path: Option<&Path>, now: SystemTime) -> io::Result<PathBuf> {
    if let Some(path) = path {
        std::fs::write(path, image)?;
        return Ok(path.to_owned());
    }
    let stem = format!("/tmp/multishell-screenshot-{}", local_timestamp(now));
    for attempt in 0..MOST_NAME_ATTEMPTS {
        let suffix = if attempt == 0 {
            String::new()
        } else {
            format!("-{attempt}")
        };
        let file = PathBuf::from(format!("{stem}{suffix}.png"));
        // Exclusive, so neither a file nor a link planted at the name is written through.
        match OpenOptions::new().write(true).create_new(true).open(&file) {
            Ok(mut opened) => {
                opened.write_all(image)?;
                return Ok(file);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists))
}

/// `yyyyMMdd-HHmmss-SSS` in local time, so screenshots in a row keep apart.
fn local_timestamp(now: SystemTime) -> String {
    let local = jiff::Timestamp::try_from(now)
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
        .to_zoned(jiff::tz::TimeZone::system());
    local.strftime("%Y%m%d-%H%M%S-%3f").to_string()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_screenshot_under_tmp_never_writes_through_a_name_already_there() {
        let moment = SystemTime::UNIX_EPOCH + Duration::from_secs(86_400 * 365);
        let planted = write_screenshot(&[0], None, moment).unwrap();
        let target = tempfile::NamedTempFile::new_in("/tmp").unwrap();
        std::fs::write(target.path(), [9]).unwrap();
        std::fs::remove_file(&planted).unwrap();
        std::os::unix::fs::symlink(target.path(), &planted).unwrap();

        let written = write_screenshot(&[1, 2, 3], None, moment).unwrap();

        let _ = std::fs::remove_file(&planted);
        let read = std::fs::read(&written);
        let _ = std::fs::remove_file(&written);
        assert_eq!(std::fs::read(target.path()).unwrap(), [9]);
        assert_ne!(written, planted);
        assert_eq!(read.unwrap(), [1, 2, 3]);
    }

    #[test]
    fn the_timestamp_reads_year_to_millisecond() {
        let moment = SystemTime::UNIX_EPOCH + Duration::from_millis(1_234);
        let stamp = local_timestamp(moment);
        assert_eq!(stamp.len(), "yyyyMMdd-HHmmss-SSS".len(), "{stamp}");
        assert!(stamp.ends_with("-234"), "{stamp}");
    }
}
