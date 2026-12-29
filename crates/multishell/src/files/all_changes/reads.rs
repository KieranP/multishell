//! The All changes tab's reads of the files near the screen, and the rows and colours they land.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use gpui::{AppContext, Context};
use multishell_daemon::{DiffLine, FileRead};

use super::super::diff::diff_rows::FileRows;
use super::super::file_reads::{
    Coloring, ReadyContent, SplitRule, color_in_background, ready_content,
};
use super::super::notice::Notice;
use super::super::read_pace::is_cut_off;
use super::super::review::{HostsReviewCards, ReviewComposer};
use super::{AllChangesTab, Content};
use crate::app::log_error;
use crate::hosts::Hosts;
use crate::words::t;

/// The rows the tab holds across its files before a file shows a notice.
const ROW_CAP: usize = 200_000;
/// Files read at once, so the first fill neither waits on one nor floods git.
const READS_AT_ONCE: usize = 4;

/// Whether a file owed a read is read now and not once scrolled to, as the composer's is: a
/// comment added is checked against its lines.
pub(super) fn is_read_at_once(
    path: &str,
    near: &HashSet<String>,
    composer: Option<&ReviewComposer>,
) -> bool {
    near.contains(path) || composer.is_some_and(|it| it.path == path)
}

impl AllChangesTab {
    pub(super) fn pump_reads(&mut self, cx: &mut Context<AllChangesTab>) {
        if !self.is_on_screen(cx) {
            return;
        }
        let (Some(order), Some(client)) = (
            self.read_with.clone(),
            Hosts::of_worktree(&self.worktree, cx),
        ) else {
            return;
        };
        let room = READS_AT_ONCE.saturating_sub(self.reads.len());
        let (reads, near, composer) = (&self.reads, &self.near, self.composer.as_ref());
        let starting = self.read_queue.next_reads(
            |path| is_read_at_once(path, near, composer),
            |path| reads.contains_key(path),
            room,
        );
        for path in starting {
            let reading = client.read_file(
                self.worktree.to_path_buf(),
                path.clone(),
                order.clone(),
                None,
            );
            let for_build = path.clone();
            let for_landing = path.clone();
            let shows_text = self
                .file_of(&path)
                .is_some_and(|file| self.file_rows(file).is_some());
            let coloring = Coloring {
                is_waited_for: shows_text,
                split_rule: self.split_rule(),
            };
            let started = Instant::now();
            let task = cx.spawn(async move |view, cx| {
                let read = reading.await;
                let was_cut_off = is_cut_off(&read);
                let content = match read {
                    Ok(read) => {
                        let is_file_gone = read.is_file_gone;
                        let built = cx
                            .background_spawn(async move { content_of(read, &for_build, coloring) })
                            .await;
                        Some((built, is_file_gone))
                    }
                    Err(error) => {
                        log_error("reading a file for All changes", &error);
                        None
                    }
                };
                let _gone = view.update(cx, |view, cx| {
                    // First reads, as the list is scrolled, hold no later change back.
                    if shows_text && !was_cut_off {
                        let share = started.elapsed() / view.reads.len().max(1) as u32;
                        view.list_pace.note_further_cost(share);
                    }
                    view.reads.remove(&for_landing);
                    if let Some(((content, lines_to_color), is_file_gone)) = content {
                        view.land_read(&for_landing, content, is_file_gone, cx);
                        if let Some(lines) = lines_to_color {
                            view.color_rows(for_landing, lines, coloring.split_rule, cx);
                        }
                    }
                    view.pump_reads(cx);
                });
            });
            self.reads.insert(path, task);
        }
    }

    /// `content` is `None` where git or the disk could not answer, which leaves
    /// the rows last read.
    pub(super) fn land_read(
        &mut self,
        path: &str,
        content: Option<Content>,
        is_file_gone: bool,
        cx: &mut Context<AllChangesTab>,
    ) {
        let keeps_rows = self.files.iter().any(|file| {
            file.change.path == path
                && file.is_file_gone == is_file_gone
                && matches!(file.content, Content::Rows(_))
        });
        if content.is_none() && keeps_rows {
            return;
        }
        let content = content.unwrap_or_else(|| Content::Notice(Notice::unreadable()));
        self.land_file(path, content, is_file_gone, cx);
    }

    /// As a file tab's: the rows `path`'s box shows, coloured once parsed.
    pub(super) fn color_rows(
        &self,
        path: String,
        lines: Vec<DiffLine>,
        split_rule: SplitRule,
        cx: &Context<AllChangesTab>,
    ) {
        let Some(rows) = self.file_of(&path).and_then(|file| self.file_rows(file)) else {
            return;
        };
        let rows = rows.clone();
        let coloring = color_in_background(&rows, lines, path.clone(), split_rule, cx);
        cx.spawn(async move |view, cx| {
            let (colored, _) = coloring.await;
            let _gone = view.update(cx, |view, cx| view.land_colors(&path, &rows, colored, cx));
        })
        .detach();
    }

    fn land_colors(
        &mut self,
        path: &str,
        uncolored: &Arc<FileRows>,
        colored: FileRows,
        cx: &mut Context<AllChangesTab>,
    ) {
        let file = self.files.iter_mut().find(|it| it.change.path == path);
        let Some(Content::Rows(shown)) = file.map(|file| &mut file.content) else {
            return;
        };
        if !Arc::ptr_eq(shown, uncolored) {
            return;
        }
        *shown = Arc::new(colored);
        if let Some(measured) = self.column_cache.get_mut(path) {
            measured.take_colors(uncolored, shown);
        }
        cx.notify();
    }

    pub(super) fn land_file(
        &mut self,
        path: &str,
        content: Content,
        is_file_gone: bool,
        cx: &mut Context<AllChangesTab>,
    ) {
        let Some(file) = self.file_of(path) else {
            return;
        };
        let last_text = self
            .file_rows(file)
            .filter(|_| is_file_gone)
            .and_then(FileRows::kept_once_gone);
        let landed = last_text.map_or(content, Content::Rows);
        let stepped = self.stepped_change_in(path).or_else(|| {
            let (_, change) = self.unread_change.take_if(|(unread, _)| unread == path)?;
            Some(change)
        });
        let Some(file) = self.files.iter_mut().find(|file| file.change.path == path) else {
            return;
        };
        file.is_file_gone = is_file_gone;
        let previous = std::mem::replace(&mut file.content, landed);
        let previous_rows = previous.rows().map(Arc::as_ref);
        self.hold_to_row_cap();
        self.carry_selection(path, previous_rows);
        self.forget_gutter_of(path);
        self.follow_quotes(path, previous_rows, is_file_gone, cx);
        let is_stepped_file = self
            .stepped_file()
            .is_some_and(|file| file.change.path == path);
        if is_stepped_file {
            self.stepped = None;
        }
        self.rebuild(cx);
        if self
            .kept_place
            .as_ref()
            .is_some_and(|kept| kept.path == path)
        {
            self.put_place_back(cx);
        }
        if let Some(change) = stepped {
            self.stepped = self.item_of_change(path, &change);
        }
    }

    /// Lets go of the rows of files past the cap, counted down the list, and owes a read to
    /// one there is room for again.
    pub(super) fn hold_to_row_cap(&mut self) {
        let mut rows_before = 0;
        let mut let_go = Vec::new();
        for file in &mut self.files {
            let is_past = rows_before >= ROW_CAP;
            match &file.content {
                Content::Rows(_) if is_past => {
                    file.content = Content::PastRowCap;
                    let_go.push(file.change.path.clone());
                }
                Content::Rows(rows) => rows_before += rows.unified.len(),
                Content::PastRowCap if !is_past => {
                    file.content = Content::Unread;
                    self.read_queue.push(&file.change.path);
                }
                Content::Unread | Content::Notice(_) | Content::PastRowCap => {}
            }
        }
        if let_go.is_empty() {
            return;
        }
        for path in &let_go {
            self.column_cache.remove(path);
            self.file_matches.remove(path);
            self.forget_gutter_of(path);
        }
        self.drop_unread_selection();
    }
}

pub(super) fn image_notice() -> Content {
    Content::Notice(Notice::opening_a_tab(t!("all-changes-image")))
}

/// A read made into what the file's box shows, `None` where git or the disk
/// could not answer, and the lines to colour it from after. Blocking.
pub(super) fn content_of(
    read: FileRead,
    path: &str,
    coloring: Coloring,
) -> (Option<Content>, Option<Vec<DiffLine>>) {
    let content = match ready_content(read.content, path, coloring) {
        ReadyContent::Rows(rows, _) if rows.unified.is_empty() => {
            Content::Notice(Notice::without_action(t!("all-changes-empty-file")))
        }
        ReadyContent::Rows(rows, lines_to_color) => {
            return (Some(Content::Rows(Arc::new(rows))), lines_to_color);
        }
        ReadyContent::Image { .. } => image_notice(),
        ReadyContent::Notice(notice) => Content::Notice(notice),
        ReadyContent::Unreadable => return (None, None),
    };
    (Some(content), None)
}

#[cfg(test)]
mod tests {
    use super::super::ChangedFile;
    use super::super::tests::{added_rows, land, path, tab_of};
    use super::*;

    #[gpui::test]
    fn a_file_past_the_row_cap_by_itself_shows_and_the_next_one_read_does_not(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = tab_of(vec![Content::Unread, Content::Unread], cx);
        let over_the_cap = vec![""; ROW_CAP + 1];

        view.update(cx, |view, cx| {
            view.land_file(&path(0), added_rows(&over_the_cap), false, cx);
            view.land_file(&path(1), added_rows(&["a"]), false, cx);
        });

        view.read_with(cx, |view, _| {
            assert!(matches!(view.files[0].content, Content::Rows(_)));
            assert!(matches!(view.files[1].content, Content::PastRowCap));
        });
    }

    fn rows_held(view: &AllChangesTab) -> Vec<Option<usize>> {
        let rows_of = |file: &ChangedFile| match &file.content {
            Content::Rows(rows) => Some(rows.unified.len()),
            _ => None,
        };
        view.files.iter().map(rows_of).collect()
    }

    #[gpui::test]
    fn a_file_read_again_keeps_its_rows_whatever_the_files_after_it_hold(
        cx: &mut gpui::TestAppContext,
    ) {
        let to_the_cap = added_rows(&vec![""; ROW_CAP]);
        let (view, cx) = tab_of(vec![added_rows(&["a"]), to_the_cap], cx);

        view.update(cx, |view, cx| {
            view.land_file(&path(0), added_rows(&["a", "b"]), false, cx);
        });

        view.read_with(cx, |view, _| {
            assert_eq!(rows_held(view), [Some(2), Some(ROW_CAP)]);
        });
    }

    #[gpui::test]
    fn a_file_read_above_others_puts_those_its_rows_push_past_the_cap_there(
        cx: &mut gpui::TestAppContext,
    ) {
        let contents = vec![Content::Unread, added_rows(&["a"]), added_rows(&["b"])];
        let (view, cx) = tab_of(contents, cx);

        view.update(cx, |view, cx| {
            view.land_file(&path(0), added_rows(&vec![""; ROW_CAP - 1]), false, cx);
        });

        view.read_with(cx, |view, _| {
            assert_eq!(rows_held(view), [Some(ROW_CAP - 1), Some(1), None]);
            assert_eq!(view.column_cache.get(&path(2)).map(|_| ()), None);
        });
    }

    #[gpui::test]
    fn a_file_past_the_cap_is_read_once_the_rows_before_it_shrink_or_their_file_goes(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = tab_of(vec![Content::Unread, Content::Unread], cx);
        let fill = |cx: &mut gpui::VisualTestContext| {
            land(&[path(0), path(1)], &view, cx);
            view.update(cx, |view, cx| {
                view.read_queue.clear();
                view.land_file(&path(0), added_rows(&vec![""; ROW_CAP]), false, cx);
                view.land_file(&path(1), added_rows(&["a"]), false, cx);
                assert_eq!(rows_held(view), [Some(ROW_CAP), None]);
                assert!(!view.read_queue.holds(&path(1)));
            });
        };
        let is_owed = |cx: &mut gpui::VisualTestContext| {
            view.read_with(cx, |view, _| {
                let file = view.file_of(&path(1)).unwrap();
                matches!(view.files[file].content, Content::Unread)
                    && view.read_queue.holds(&path(1))
            })
        };

        fill(cx);
        land(&[path(0), path(1)], &view, cx);
        assert!(!is_owed(cx));
        view.update(cx, |view, cx| {
            view.land_file(&path(0), added_rows(&["a"]), false, cx);
        });
        assert!(is_owed(cx));

        fill(cx);
        land(&[path(1)], &view, cx);
        assert!(is_owed(cx));
    }
}
