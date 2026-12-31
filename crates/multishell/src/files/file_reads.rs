//! What a worktree's files are read against and laid out by, and a read made into rows
//! to draw.

use std::time::{Duration, Instant};

use gpui::{App, AppContext, SvgRenderer, Task};
use multishell_core::model::settings::{ChangeScope, FileTabLayout};
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::{
    ClientError, CommittedImage, DiffLine, FileContent, FileRead, FileReadOrder, ImageBytes,
    RequestFailure, TEXT_SIZE_LIMIT,
};
use multishell_git::ChangesSince;
use multishell_highlight::{Highlighter, Language};

use super::bar_options::BarOption;
use super::diff::diff_rows::FileRows;
use super::image_copies::{ImageCopies, ReadCopies, UndecodedLength, decoded_copies};
use super::notice::Notice;
use crate::git_state;
use crate::workspace_state::saved_workspace;

/// The chosen layout, but Unified where the rows offer no split.
pub(super) fn shows_split(rows: &FileRows, cx: &App) -> bool {
    rows.offers_split() && is_split_chosen(cx)
}

pub(super) fn is_split_chosen(cx: &App) -> bool {
    FileTabLayout::chosen(cx) == FileTabLayout::Split
}

/// The scope the worktree's tabs read under: Modified where no base is known.
pub(crate) fn shown_scope(worktree: &WorktreeId, cx: &App) -> ChangeScope {
    scope_read_against(read_order(worktree, cx).as_ref())
}

/// What a file of the worktree is read against: the scope and base the
/// workspace shows, and its diff algorithm.
pub(super) fn read_order(worktree: &WorktreeId, cx: &App) -> Option<FileReadOrder> {
    let workspace = saved_workspace(cx)?;
    let project = &workspace.worktree(worktree)?.project_id;
    let since = git_state::changes_since(workspace.change_scope, project, cx);
    Some(FileReadOrder {
        since: since.unwrap_or(ChangesSince::Head),
        algorithm: workspace.diff_algorithm,
    })
}

/// The scope whose rows a read by `order` holds: Branch falls back to Modified
/// where the project has no base, as does a tab nothing was read for.
pub(super) fn scope_read_against(order: Option<&FileReadOrder>) -> ChangeScope {
    match order.map(|it| &it.since) {
        Some(ChangesSince::BranchedFrom(_)) => ChangeScope::Branch,
        _ => ChangeScope::Modified,
    }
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

/// Which rows a tab draws in two columns while Split is chosen; `None` while Unified is.
pub(super) type SplitRule = Option<fn(&FileRows) -> bool>;

/// How a read's rows get their colours. A first read shows at once, a parse
/// taking up to 0.4 s; one over rows shown waits, or colours would blink.
#[derive(Clone, Copy)]
pub(super) struct Coloring {
    pub(super) is_waited_for: bool,
    pub(super) split_rule: SplitRule,
}

/// A read's content as far as both tabs make it alike.
pub(super) enum ReadyContent {
    /// With the lines still to colour the rows by.
    Rows(FileRows, Option<Vec<DiffLine>>),
    Image {
        on_disk: Option<ImageBytes>,
        committed: CommittedImage,
    },
    Notice(Notice),
    /// git or the disk could not answer.
    Unreadable,
}

/// Blocking.
pub(super) fn ready_content(content: FileContent, path: &str, coloring: Coloring) -> ReadyContent {
    match content {
        FileContent::Text {
            lines,
            marks_staging,
            has_mode_change,
        } => {
            let rows = FileRows::build(&lines, marks_staging, has_mode_change);
            if language_of(&lines, path).is_none() {
                ReadyContent::Rows(rows, None)
            } else if coloring.is_waited_for {
                let colored = colored_rows(rows, &lines, path, coloring.split_rule);
                ReadyContent::Rows(colored, None)
            } else {
                ReadyContent::Rows(rows, Some(lines))
            }
        }
        FileContent::Image { on_disk, committed } => ReadyContent::Image { on_disk, committed },
        FileContent::Binary { bytes } => ReadyContent::Notice(Notice::binary(bytes)),
        FileContent::Missing => ReadyContent::Notice(Notice::missing()),
        FileContent::TooLarge { bytes } => ReadyContent::Notice(Notice::too_large(bytes)),
        FileContent::Unreadable => ReadyContent::Unreadable,
    }
}

/// `rows` coloured off the main thread, and how long that took.
pub(super) fn color_in_background(
    rows: &FileRows,
    lines: Vec<DiffLine>,
    path: String,
    split_rule: SplitRule,
    cx: &App,
) -> Task<(FileRows, Duration)> {
    let rows = rows.clone();
    cx.background_spawn(async move {
        let started = Instant::now();
        let colored = colored_rows(rows, &lines, &path, split_rule);
        (colored, started.elapsed())
    })
}

/// `rows` coloured by the language their file's path names. Blocking.
pub(super) fn colored_rows(
    rows: FileRows,
    lines: &[DiffLine],
    path: &str,
    split_rule: SplitRule,
) -> FileRows {
    let Some(language) = language_of(lines, path) else {
        return rows;
    };
    let mut highlighter = Highlighter::new();
    let is_for_split = split_rule.is_some_and(|draws_split| draws_split(&rows));
    rows.colored(lines, is_for_split, &mut |text, kept| match kept {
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
    last_copies: Option<&ImageCopies>,
    svg: &SvgRenderer,
    coloring: Coloring,
) -> (Built, Option<Vec<DiffLine>>) {
    let built = match ready_content(read.content, path, coloring) {
        ReadyContent::Rows(rows, lines_to_color) => {
            return (Built::Text(rows), lines_to_color);
        }
        ReadyContent::Image { on_disk, committed } => {
            let is_committed_copy_unread = committed == CommittedImage::Unreadable;
            match decoded_copies(on_disk, committed, last_copies, svg) {
                Ok(copies) => Built::Image(copies),
                Err(UndecodedLength(bytes)) if bytes > TEXT_SIZE_LIMIT => {
                    Built::Notice(Notice::too_large(bytes))
                }
                Err(_) if is_committed_copy_unread => Built::Unreadable,
                Err(UndecodedLength(bytes)) => Built::Notice(Notice::binary(bytes)),
            }
        }
        ReadyContent::Notice(notice) => Built::Notice(notice),
        ReadyContent::Unreadable => Built::Unreadable,
    };
    (built, None)
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::ProjectId;

    use super::*;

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
