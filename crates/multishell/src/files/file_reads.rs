//! What a worktree's files are read against and laid out by, and a read made into rows
//! to draw.

use gpui::{App, SvgRenderer};
use multishell_core::model::settings::{ChangeScope, FileTabLayout};
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::{
    ClientError, CommittedImage, DiffLine, FileContent, FileRead, FileReadOrder, RequestFailure,
    TEXT_SIZE_LIMIT,
};
use multishell_git::ChangesSince;
use multishell_highlight::{Highlighter, Language};

use super::diff::diff_rows::FileRows;
use super::image_copies::{ReadCopies, UndecodedLength, decoded_copies};
use super::notice::Notice;
use super::review::scope_read_against;
use crate::git_state;
use crate::workspace_state::saved_workspace;

/// The chosen layout, but Unified where the rows offer no split.
pub(super) fn shows_split(rows: &FileRows, cx: &App) -> bool {
    rows.offers_split() && is_split_chosen(cx)
}

pub(super) fn is_split_chosen(cx: &App) -> bool {
    saved_workspace(cx).is_some_and(|it| it.file_tab_layout == FileTabLayout::Split)
}

/// The scope the worktree's tabs read under: Modified where no base is known.
pub(crate) fn shown_scope(worktree: &WorktreeId, cx: &App) -> ChangeScope {
    let order = read_order(worktree, cx);
    order.map_or(ChangeScope::Modified, |order| {
        scope_read_against(&order.since)
    })
}

/// What a file of the worktree is read against: the scope and base the
/// workspace shows, and its diff algorithm.
pub(super) fn read_order(worktree: &WorktreeId, cx: &App) -> Option<FileReadOrder> {
    let workspace = saved_workspace(cx)?;
    let project = &workspace.worktree(worktree)?.project_id;
    let base = git_state::default_branch_of(project, cx);
    let since = match (workspace.change_scope, base) {
        (ChangeScope::Branch, Some(base)) => ChangesSince::BranchedFrom(base.full_name.clone()),
        _ => ChangesSince::Head,
    };
    Some(FileReadOrder {
        since,
        algorithm: workspace.diff_algorithm,
    })
}

pub(super) fn failed_for_want_of_git(error: &ClientError) -> bool {
    matches!(error, ClientError::Refused(RequestFailure::NoGit))
}

fn language_of(lines: &[DiffLine], path: &str) -> Option<Language> {
    // The file on disk's own, which a diff lists after the committed one it replaced.
    let first_line = lines
        .iter()
        .find(|line| line.new_number == Some(1))
        .or_else(|| lines.iter().find(|line| line.old_number == Some(1)))
        .map(|line| line.text.as_str());
    Language::for_path(path, first_line)
}

/// A read text's rows, and the lines still to colour: a first read shows at once, a parse taking up
/// to 0.4 s; one over rows shown waits, or colours would blink. Blocking.
pub(super) fn read_rows(
    lines: Vec<DiffLine>,
    marks_staging: bool,
    has_mode_change: bool,
    path: &str,
    waits_for_colours: bool,
    is_for_split: bool,
) -> (FileRows, Option<Vec<DiffLine>>) {
    let rows = FileRows::build(&lines, marks_staging, has_mode_change);
    if language_of(&lines, path).is_none() {
        (rows, None)
    } else if waits_for_colours {
        (coloured_rows(rows, &lines, path, is_for_split), None)
    } else {
        (rows, Some(lines))
    }
}

/// `rows` coloured by the language their file's path names. Blocking.
pub(super) fn coloured_rows(
    rows: FileRows,
    lines: &[DiffLine],
    path: &str,
    is_for_split: bool,
) -> FileRows {
    let Some(language) = language_of(lines, path) else {
        return rows;
    };
    let mut highlighter = Highlighter::new();
    rows.coloured(lines, is_for_split, &mut |text, kept| match kept {
        Some(kept) => highlighter.highlight_within(text, language, kept),
        None => highlighter.highlight(text, language),
    })
}

/// A read's content made ready off the main thread.
pub(super) enum Built {
    Text(FileRows),
    Image(ReadCopies),
    Notice(Notice),
    /// git or the disk could not answer.
    Unreadable,
}

impl Built {
    pub(super) fn lacks_gits_answer(&self) -> bool {
        match self {
            Built::Unreadable => true,
            Built::Image(copies) => copies.is_committed_copy_unread(),
            Built::Text(_) | Built::Notice(_) => false,
        }
    }
}

pub(super) fn built(
    read: FileRead,
    path: &str,
    svg: &SvgRenderer,
    waits_for_colours: bool,
    is_for_split: bool,
) -> (Built, Option<Vec<DiffLine>>) {
    let built = match read.content {
        FileContent::Text {
            lines,
            marks_staging,
            has_mode_change,
        } => {
            let (rows, lines_to_colour) = read_rows(
                lines,
                marks_staging,
                has_mode_change,
                path,
                waits_for_colours,
                is_for_split,
            );
            return (Built::Text(rows), lines_to_colour);
        }
        FileContent::Image { on_disk, committed } => {
            let is_committed_copy_unread = committed == CommittedImage::Unreadable;
            match decoded_copies(on_disk, committed, svg) {
                Ok(copies) => Built::Image(copies),
                Err(UndecodedLength(bytes)) if bytes > TEXT_SIZE_LIMIT => {
                    Built::Notice(Notice::too_large(bytes))
                }
                Err(_) if is_committed_copy_unread => Built::Unreadable,
                Err(UndecodedLength(bytes)) => Built::Notice(Notice::binary(bytes)),
            }
        }
        FileContent::Binary { bytes } => Built::Notice(Notice::binary(bytes)),
        FileContent::Missing => Built::Notice(Notice::missing()),
        FileContent::TooLarge { bytes } => Built::Notice(Notice::too_large(bytes)),
        FileContent::Unreadable => Built::Unreadable,
    };
    (built, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use multishell_core::model::project::ProjectId;

    #[test]
    fn under_branch_a_file_is_read_against_the_bases_full_name_which_no_tag_ties_with() {
        let (_folder, mut store) = crate::workspace::tests::store_with_one_project();
        store.set_change_scope(ChangeScope::Branch);
        let repository = WorktreeId::new("/repos/demo");
        let cx = gpui::TestAppContext::single();

        let order = cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            let base = git_state::default_branch_for_test("main");
            git_state::hear_default_branch_for_test(ProjectId::new(&repository), Some(base), cx);
            read_order(&repository, cx).unwrap()
        });

        let full_name = "refs/heads/main".to_owned();
        assert_eq!(order.since, ChangesSince::BranchedFrom(full_name));
    }
}
