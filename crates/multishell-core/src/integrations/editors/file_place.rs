//! A line and column in a file, in the words each editor's own command takes.

use serde::{Deserialize, Serialize};

use super::Editor;

/// Both count from one, as compilers print them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilePlace {
    pub line: u32,
    pub column: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceSyntax {
    /// `file:12:5`
    AfterPath,
    /// `--goto file:12:5`
    GotoOption,
    /// `--line 12 --column 5 file`
    LineOptions,
    /// `+12 file`, which takes no column.
    PlusLine,
    /// `+12:5 file`
    PlusLineAndColumn,
    /// `+12 file`, or `+call cursor(12,5)` for a column.
    PlusCursorCall,
}

/// What follows an editor's command, the options before the target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorWords {
    pub options: Vec<String>,
    pub target: String,
}

/// The target alone where the editor takes no place, so it still opens.
pub fn editor_words(editor: &Editor, target: &str, place: Option<FilePlace>) -> EditorWords {
    let mut words = EditorWords {
        options: Vec::new(),
        target: target.to_owned(),
    };
    let Some((place, syntax)) = place.zip(editor.place_syntax) else {
        return words;
    };
    let line = place.line;
    let line_and_column = match place.column {
        Some(column) => format!("{line}:{column}"),
        None => line.to_string(),
    };
    match syntax {
        PlaceSyntax::AfterPath => words.target = format!("{target}:{line_and_column}"),
        PlaceSyntax::GotoOption => {
            words.options.push("--goto".to_owned());
            words.target = format!("{target}:{line_and_column}");
        }
        PlaceSyntax::LineOptions => {
            words
                .options
                .extend(["--line".to_owned(), line.to_string()]);
            if let Some(column) = place.column {
                words
                    .options
                    .extend(["--column".to_owned(), column.to_string()]);
            }
        }
        PlaceSyntax::PlusLine => words.options.push(format!("+{line}")),
        PlaceSyntax::PlusLineAndColumn => words.options.push(format!("+{line_and_column}")),
        PlaceSyntax::PlusCursorCall => words.options.push(match place.column {
            Some(column) => format!("+call cursor({line},{column})"),
            None => format!("+{line}"),
        }),
    }
    words
}

#[cfg(test)]
mod tests {
    use super::super::{EDITORS, EditorKind, editor};
    use super::*;

    const FILE: &str = "/repo/a b.rs";

    fn words(id: &str, line: u32, column: Option<u32>) -> Vec<String> {
        let place = FilePlace { line, column };
        let words = editor_words(editor(id).unwrap(), FILE, Some(place));
        words.options.into_iter().chain([words.target]).collect()
    }

    #[test]
    fn each_editor_is_told_the_line_and_column_in_its_own_words() {
        let at = |id| words(id, 12, Some(5));
        assert_eq!(at("vscode"), ["--goto", "/repo/a b.rs:12:5"]);
        assert_eq!(at("zed"), ["/repo/a b.rs:12:5"]);
        assert_eq!(at("helix"), ["/repo/a b.rs:12:5"]);
        assert_eq!(at("rider"), ["--line", "12", "--column", "5", FILE]);
        assert_eq!(at("bbedit"), ["+12", FILE]);
        assert_eq!(at("emacs"), ["+12:5", FILE]);
        assert_eq!(at("nvim"), ["+call cursor(12,5)", FILE]);
    }

    #[test]
    fn a_line_without_a_column_names_the_line_alone() {
        let at = |id| words(id, 12, None);
        assert_eq!(at("vscode"), ["--goto", "/repo/a b.rs:12"]);
        assert_eq!(at("sublime"), ["/repo/a b.rs:12"]);
        assert_eq!(at("rider"), ["--line", "12", FILE]);
        assert_eq!(at("emacs"), ["+12", FILE]);
        assert_eq!(at("vim"), ["+12", FILE]);
    }

    #[test]
    fn an_editor_that_takes_no_place_or_is_given_none_still_gets_the_file() {
        assert_eq!(words("nova", 12, Some(5)), [FILE]);
        let alone = editor_words(editor("vscode").unwrap(), FILE, None);
        assert_eq!((alone.options, alone.target.as_str()), (Vec::new(), FILE));
    }

    #[test]
    fn no_applications_option_holds_a_blank_as_its_daemon_splits_them_at_one() {
        for editor in EDITORS
            .iter()
            .filter(|it| it.kind == EditorKind::Application)
        {
            let place = FilePlace {
                line: 12,
                column: Some(5),
            };
            let words = editor_words(editor, FILE, Some(place));
            assert!(
                words.options.iter().all(|it| !it.contains(' ')),
                "{}",
                editor.id
            );
        }
    }
}
