//! A file an agent reads its hooks from: the user's settings JSON, refused unless
//! plain JSON, or a file of ours written whole. See agents/reports-and-hooks.md.

mod number_literal;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use multishell_core::on_disk::link_target;
use multishell_core::shared::hooks::write_hook_file;
use multishell_core::shared::json::comments::without_comments;
use multishell_core::shared::json::object_keys::has_repeated_keys;
use multishell_core::shared::json::pretty_text_in_serialization_order;
use serde_json::{Map, Value};

pub(crate) type Settings = Map<String, Value>;

/// Why a hook file was left as it was.
#[derive(Debug, thiserror::Error)]
pub enum HookFileError {
    /// A comment or trailing comma is the usual reason. Parsing loosely and
    /// writing back strictly would lose them.
    #[error("{} is not plain JSON, so Multishell will not rewrite it.", .0.display())]
    Unparsable(PathBuf),
    /// Nowhere to put a `hooks` key.
    #[error("{} is not a JSON object, so Multishell will not rewrite it.", .0.display())]
    UnexpectedSettingsShape(PathBuf),
    #[error(
        "{} holds something under {section} that Multishell does not recognise.",
        file.display()
    )]
    UnexpectedSectionShape { file: PathBuf, section: String },
    /// One event holds something other than the documented list of hooks.
    #[error(
        "{} holds something under {section}.{event} that Multishell does not recognise.",
        file.display()
    )]
    UnexpectedEntriesShape {
        file: PathBuf,
        section: String,
        event: String,
    },
    #[error("{0}")]
    Io(#[from] io::Error),
}

/// An empty object for a missing or blank file; anything else it cannot read back is an error.
/// Numbers come back as marked strings; see agents/reports-and-hooks.md.
pub(crate) fn read(file: &Path) -> Result<Settings, HookFileError> {
    read_stripping_comments(file, false)
}

/// `read` past any comments, for telling whether hooks are there: a file holding
/// comments is never written, but one the user filled by hand is still installed.
pub(crate) fn read_ignoring_comments(file: &Path) -> Result<Settings, HookFileError> {
    read_stripping_comments(file, true)
}

fn read_stripping_comments(file: &Path, strips_comments: bool) -> Result<Settings, HookFileError> {
    let data = match fs::read(file) {
        Ok(data) => data,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Settings::new()),
        Err(error) => return Err(error.into()),
    };
    if data.iter().all(|it| b" \t\r\n".contains(it)) {
        return Ok(Settings::new());
    }
    let unparsable = || HookFileError::Unparsable(file.to_path_buf());
    // Strict: a lossy decode would write U+FFFD over bytes that were the user's.
    let decoded = String::from_utf8(data).map_err(|_| unparsable())?;
    let text = if strips_comments {
        without_comments(&decoded)
    } else {
        decoded
    };
    // `serde_json` keeps a repeated key's last value and the agents' `JSON.parse`
    // the same, but a rewrite would silently drop the earlier copy.
    if has_repeated_keys(&text) {
        return Err(unparsable());
    }
    match serde_json::from_str(&number_literal::marking(&text)) {
        Ok(Value::Object(settings)) => Ok(settings),
        Ok(_) => Err(HookFileError::UnexpectedSettingsShape(file.to_path_buf())),
        Err(_) => Err(unparsable()),
    }
}

pub(crate) fn write(settings: &Settings, file: &Path) -> Result<(), HookFileError> {
    back_up(file)?;
    write_whole(&render(settings), file)
}

/// A file of ours alone: written whole, with no copy kept; the caller keeps
/// one of a file of the user's that stood at that name.
pub(crate) fn write_whole(contents: &str, file: &Path) -> Result<(), HookFileError> {
    Ok(write_hook_file(file, contents)?)
}

pub(crate) fn render(settings: &Settings) -> String {
    let rendered =
        pretty_text_in_serialization_order(settings).expect("a JSON value always renders");
    number_literal::unmarking(&rendered) + "\n"
}

/// The file as it was before Multishell first touched it, held by contents
/// and placed beside the link rather than in the repo it points into.
pub(crate) fn back_up(file: &Path) -> Result<(), HookFileError> {
    let mut backup = file.as_os_str().to_owned();
    backup.push(".before-multishell");
    let backup = PathBuf::from(backup);
    if !file.exists() || backup.exists() {
        return Ok(());
    }
    fs::copy(link_target(file), backup)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    #[test]
    fn keys_are_sorted_as_swifts_json_serialization_sorted_them() {
        let settings: Settings =
            serde_json::from_str(r#"{"Stop": 1, "enabled": true, "a10": 1, "a9": 1}"#).unwrap();
        assert_eq!(
            render(&settings),
            "{\n  \"a9\" : 1,\n  \"a10\" : 1,\n  \"enabled\" : true,\n  \"Stop\" : 1\n}\n"
        );
    }

    #[test]
    fn an_empty_file_reads_as_no_settings() {
        let directory = scratch_dir("hooks");
        let file = directory.path().join("settings.json");
        fs::write(&file, "\n").unwrap();
        assert!(read(&file).unwrap().is_empty());
        assert!(
            read(&directory.path().join("none.json"))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_commented_file_keeps_a_url_in_a_string_starting_with_a_combining_mark() {
        let directory = scratch_dir("hooks");
        let file = directory.path().join("settings.json");
        fs::write(
            &file,
            "{\"a\": \"\u{0301}see https://x\", \"b\": 1} // note",
        )
        .unwrap();
        let settings = read_ignoring_comments(&file).unwrap();
        assert_eq!(settings["a"], "\u{0301}see https://x");
    }

    #[test]
    fn a_rendered_empty_object_opens_over_a_blank_line_as_swift_wrote_it() {
        assert_eq!(render(&Settings::new()), "{\n\n}\n");
    }

    #[test]
    fn an_error_says_what_it_would_not_rewrite_in_the_helpers_words() {
        let file = PathBuf::from("/h/.claude/settings.json");
        assert_eq!(
            HookFileError::Unparsable(file.clone()).to_string(),
            "/h/.claude/settings.json is not plain JSON, so Multishell will not rewrite it."
        );
        assert_eq!(
            HookFileError::UnexpectedEntriesShape {
                file,
                section: "hooks".to_owned(),
                event: "Stop".to_owned()
            }
            .to_string(),
            "/h/.claude/settings.json holds something under hooks.Stop that Multishell does not recognise."
        );
    }
}
