//! What a shell or an agent reads files dropped, pasted or handed to it by: words on one line.
//! See docs/design/terminals/paste-and-drop.md.

use std::path::{Path, PathBuf};

use crate::integrations::shells::any_shell_quoted;
use crate::shared::path_id::path_as_id;

/// How an agent's prompt names files.
pub struct FileMentions {
    pub prefix: &'static str,
    /// A file inside it is named from there, one outside by its whole path.
    pub relative_to: Option<PathBuf>,
}

/// Quoted paths, or `mentions`; `None` where every file is left out.
pub fn file_path_text(files: &[PathBuf], mentions: Option<&FileMentions>) -> Option<String> {
    let words: Vec<String> = files
        .iter()
        .filter_map(|file| {
            let path = typable_path(file)?;
            let mention = mentions.and_then(|mentions| mention(file, &path, mentions));
            Some(mention.unwrap_or_else(|| any_shell_quoted(&path)))
        })
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// `None` for a name with a control character: a newline would press Return,
/// and no quoting reaches through a terminal.
fn typable_path(file: &Path) -> Option<String> {
    let path = path_as_id(file).to_str()?.to_owned();
    (!path.contains(char::is_control)).then_some(path)
}

fn mention(file: &Path, path: &str, mentions: &FileMentions) -> Option<String> {
    let below = mentions
        .relative_to
        .as_deref()
        .and_then(|directory| path_below(file, directory));
    let named = below.as_deref().unwrap_or(path);
    is_mentionable(named).then(|| format!("{}{}", mentions.prefix, named.replace(' ', "\\ ")))
}

/// Claude Code's mention ends at any Unicode space and escapes only an ASCII
/// one, so a screenshot's narrow no-break space or a backslash cuts it short.
fn is_mentionable(path: &str) -> bool {
    !path.contains(|character: char| {
        character == '\\' || (character != ' ' && character.is_whitespace())
    })
}

/// Compared as spelled, then resolved: an agent's getcwd names a symlink's
/// target. `None` for the directory itself, as an empty mention names nothing.
fn path_below(file: &Path, directory: &Path) -> Option<String> {
    let strictly_below = |file: &Path, directory: &Path| {
        let below = file.strip_prefix(directory).ok()?.to_str()?;
        (!below.is_empty()).then(|| below.to_owned())
    };
    strictly_below(&path_as_id(file), &path_as_id(directory)).or_else(|| {
        let resolved = file.canonicalize().ok()?;
        strictly_below(
            &path_as_id(&resolved),
            &path_as_id(&directory.canonicalize().ok()?),
        )
    })
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    const DIRECTORY: &str = "/repos/demo";

    fn quoted(files: &[&str]) -> Option<String> {
        let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
        file_path_text(&files, None)
    }

    fn mentioned(files: &[&str], relative_to: Option<&str>) -> Option<String> {
        let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
        let mentions = FileMentions {
            prefix: "@",
            relative_to: relative_to.map(PathBuf::from),
        };
        file_path_text(&files, Some(&mentions))
    }

    #[test]
    fn several_paths_for_a_shell_are_one_line_of_quoted_words() {
        assert_eq!(
            quoted(&["/repos/demo/a.swift", "/repos/demo/My Notes.md"]).as_deref(),
            Some("/repos/demo/a.swift '/repos/demo/My Notes.md'")
        );
    }

    #[test]
    fn a_backslash_ending_a_name_cannot_carry_the_next_out_of_its_quotes() {
        assert_eq!(
            quoted(&[r"/repos/demo/a\", "/repos/demo/x; touch pwned; #"]).as_deref(),
            Some(r"'/repos/demo/a'\\'' '/repos/demo/x; touch pwned; #'")
        );
    }

    #[test]
    fn a_mention_is_relative_inside_the_directory_and_absolute_and_escaped_outside() {
        assert_eq!(
            mentioned(
                &["/repos/demo/Sources/App.swift", "/drops/shot one.png"],
                Some(DIRECTORY)
            )
            .as_deref(),
            Some(r"@Sources/App.swift @/drops/shot\ one.png")
        );
        assert_eq!(
            mentioned(&["/repos/demo-two/a.swift"], Some(DIRECTORY)).as_deref(),
            Some("@/repos/demo-two/a.swift")
        );
        assert_eq!(
            mentioned(&["/repos/demo/a.swift"], None).as_deref(),
            Some("@/repos/demo/a.swift")
        );
    }

    #[test]
    fn a_mention_of_the_directory_itself_stays_absolute() {
        assert_eq!(
            mentioned(&[DIRECTORY], Some(DIRECTORY)).as_deref(),
            Some("@/repos/demo")
        );
    }

    #[test]
    fn a_name_a_mention_cannot_spell_is_pasted_as_its_quoted_path() {
        for name in ["Shot 9.41.07\u{202F}AM.png", "a\u{00A0}b.md", r"a\b.md"] {
            let path = format!("{DIRECTORY}/{name}");
            assert_eq!(
                mentioned(&[&path], Some(DIRECTORY)),
                Some(any_shell_quoted(&path)),
                "{name}"
            );
        }
    }

    #[test]
    fn a_mention_escapes_a_space_followed_by_a_combining_mark() {
        assert_eq!(
            mentioned(&["/repos/demo/a \u{0301}b.md"], Some(DIRECTORY)).as_deref(),
            Some("@a\\ \u{0301}b.md")
        );
    }

    #[test]
    fn a_name_a_terminal_would_act_on_is_left_out_and_the_rest_still_go_in() {
        for control in ["\n", "\u{1b}[31m", "\u{7f}", "\u{9b}"] {
            let path = format!("{DIRECTORY}/a{control}b.md");
            assert_eq!(quoted(&[&path]), None, "{control:?}");
            assert_eq!(mentioned(&[&path], Some(DIRECTORY)), None, "{control:?}");
        }
        assert_eq!(
            mentioned(
                &["/repos/demo/two\nlines.md", "/repos/demo/a.swift"],
                Some(DIRECTORY)
            )
            .as_deref(),
            Some("@a.swift")
        );
    }

    #[test]
    fn a_mention_through_a_symlink_of_the_directory_stays_relative() {
        let scratch = scratch_dir("file-path-text");
        let real = scratch.path().join("real");
        let link = scratch.path().join("link");
        std::fs::create_dir_all(real.join("Sources")).unwrap();
        std::fs::write(real.join("Sources/App.swift"), "").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let dropped = link.join("Sources/App.swift");
        assert_eq!(
            mentioned(&[dropped.to_str().unwrap()], real.to_str()).as_deref(),
            Some("@Sources/App.swift")
        );
    }

    #[test]
    fn no_files_are_nothing() {
        assert_eq!(quoted(&[]), None);
        assert_eq!(mentioned(&[], Some(DIRECTORY)), None);
    }
}
