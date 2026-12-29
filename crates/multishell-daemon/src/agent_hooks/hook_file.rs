//! A file an agent reads its hooks from: the user's settings JSON, refused unless
//! plain JSON, or a file of ours written whole. See agents/hook-files.md.

mod key_order;
mod number_literal;

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::{fs, io};

use multishell_core::file_write::{copy_atomically, write_atomically_creating_directory};
use multishell_core::on_disk::link_target;
use multishell_core::shared::json::pretty_text_with_keys_in;
use multishell_core::shared::text::without_byte_order_mark;
use serde_json::{Map, Value};

use crate::agent_hooks::host_hooks::AgentHookRefusal;
use crate::agent_hooks::json::comments::without_comments;
use crate::agent_hooks::json::object_keys::has_repeated_keys;
use key_order::serialization_order;

pub(super) type Settings = Map<String, Value>;

/// An empty object for a missing or blank file; anything else it cannot read back is an error.
/// Numbers come back as marked strings; see agents/hook-files.md.
pub(super) fn read(file: &Path) -> Result<Settings, AgentHookRefusal> {
    read_stripping_comments(file, false)
}

/// `read` past any comments, for telling whether hooks are there: a file holding
/// comments is never written, but one the user filled by hand is still installed.
pub(super) fn read_ignoring_comments(file: &Path) -> Result<Settings, AgentHookRefusal> {
    read_stripping_comments(file, true)
}

fn read_stripping_comments(
    file: &Path,
    strips_comments: bool,
) -> Result<Settings, AgentHookRefusal> {
    let data = match fs::read(file) {
        Ok(data) => data,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Settings::new()),
        Err(error) => return Err(AgentHookRefusal::file_failed(file, &error)),
    };
    if data.iter().all(|it| b" \t\r\n".contains(it)) {
        return Ok(Settings::new());
    }
    let unparsable = || AgentHookRefusal::NotPlainJson {
        file: file.to_path_buf(),
    };
    // Strict: a lossy decode would write U+FFFD over bytes that were the user's.
    let decoded = String::from_utf8(data).map_err(|_| unparsable())?;
    let unmarked = without_byte_order_mark(&decoded);
    let text = match strips_comments {
        true => Cow::Owned(without_comments(unmarked)),
        false => Cow::Borrowed(unmarked),
    };
    // `serde_json` keeps a repeated key's last value and the agents' `JSON.parse`
    // the same, but a rewrite would silently drop the earlier copy.
    if has_repeated_keys(&text) {
        return Err(unparsable());
    }
    match serde_json::from_str(&number_literal::marking(&text)) {
        Ok(Value::Object(settings)) => Ok(settings),
        Ok(_) => Err(AgentHookRefusal::NotAnObject {
            file: file.to_path_buf(),
        }),
        Err(_) => Err(unparsable()),
    }
}

pub(super) fn write(settings: &Settings, file: &Path) -> Result<(), AgentHookRefusal> {
    back_up(file)?;
    write_whole(&render(settings), file)
}

/// Written whole or not at all, through a link at its end, so a dotfiles repo keeps the file.
/// Keeps no copy; the caller keeps one of a file of the user's that stood at that name.
pub(super) fn write_whole(contents: &str, file: &Path) -> Result<(), AgentHookRefusal> {
    let target = link_target(file);
    write_atomically_creating_directory(&target, contents.as_bytes())
        .map_err(|error| AgentHookRefusal::file_failed(file, &error))
}

pub(super) fn render(settings: &Settings) -> String {
    let text = pretty_text_with_keys_in(serialization_order, settings);
    number_literal::unmarking(&text) + "\n"
}

/// The file as it was before Multishell first touched it, held by contents
/// and placed beside the link rather than in the repo it points into.
pub(super) fn back_up(file: &Path) -> Result<(), AgentHookRefusal> {
    let mut backup = file.as_os_str().to_owned();
    backup.push(".before-multishell");
    let backup = PathBuf::from(backup);
    if !file.exists() || backup.exists() {
        return Ok(());
    }
    copy_atomically(&link_target(file), &backup)
        .map_err(|error| AgentHookRefusal::file_failed(file, &error))
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    #[test]
    fn keys_are_sorted_with_numbers_by_value_and_case_set_aside() {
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
    fn a_rendered_empty_object_opens_over_a_blank_line() {
        assert_eq!(render(&Settings::new()), "{\n\n}\n");
    }
}
