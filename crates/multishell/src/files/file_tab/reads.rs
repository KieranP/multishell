//! A file tab's reads: what each is asked for, when it runs, and what its answer changes.
//! See docs/design/files/file-tabs.md.

use std::sync::Arc;
use std::time::Instant;

use gpui::{App, AppContext, Context};
use multishell_core::model::settings::ChangeScope;
use multishell_daemon::{ClientError, DiffLine, FileReadOrder};
use multishell_git::ChangeKind;
use tokio::sync::oneshot;

use super::super::diff::diff_rows::FileRows;
use super::super::file_reads::{
    Built, Coloring, SplitRule, built, color_in_background, failed_for_want_of_git,
    is_split_chosen, read_order, scope_read_against,
};
use super::super::review::{GutterPointer, HostsReviewCards};
use super::{FileTab, Shown};
use crate::app::log_error;
use crate::hosts::Hosts;

/// What a read is asked for; a read under another key is thrown away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ReadKey {
    pub(super) order: FileReadOrder,
    pub(super) is_for_split: bool,
}

impl FileTab {
    pub(in crate::files) fn is_read_awaited(&self) -> bool {
        self.is_read_owed || self.reading.is_some()
    }

    pub(super) fn read_what_moved(&mut self, cx: &mut Context<FileTab>) {
        self.follow_key(cx);
        self.read_if_owed(cx);
    }

    /// On screen again after a change it only heard of.
    pub(super) fn read_if_owed(&mut self, cx: &mut Context<FileTab>) {
        if !self.is_on_screen(cx) {
            return;
        }
        self.looking = None;
        self.recounting = None;
        if self.is_read_owed && self.reading.is_none() {
            self.read_now(cx);
        }
    }

    pub(super) fn read_key(&self, cx: &App) -> Option<ReadKey> {
        Some(ReadKey {
            order: read_order(&self.worktree, cx)?,
            is_for_split: is_split_chosen(cx),
        })
    }

    /// A read under way as the scope, algorithm, base or layout moves is thrown
    /// away and the next runs at once, not at its pace.
    pub(super) fn follow_key(&mut self, cx: &mut Context<FileTab>) {
        let key = self.read_key(cx);
        if key.is_some() && key != self.read_key && self.read_key.is_some() {
            self.reading = None;
            self.read_now(cx);
        }
        self.recount_hidden_change(cx);
    }

    /// At the settle, or at the pace of ten times the last read's cost; a
    /// change heard during a read reads once after it. Off screen it is owed.
    pub(super) fn read_soon(&mut self, cx: &mut Context<FileTab>) {
        self.is_read_owed = true;
        if !self.is_on_screen(cx) {
            return self.look_for_hidden_file(cx);
        }
        if self.reading.is_some() {
            return;
        }
        let wait = self.read_pace.wait();
        self.reading = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(wait).await;
            let _gone = view.update(cx, |view, cx| {
                view.reading = None;
                view.read_now(cx);
                // Covered since, it read nothing of a file that may have gone.
                view.look_for_hidden_file(cx);
            });
        }));
    }

    pub(super) fn read_now(&mut self, cx: &mut Context<FileTab>) {
        self.read_telling(None, cx);
    }

    /// Reads the file as it now is, an edit nothing has heard of included. The
    /// answer comes once its rows land, and is an error where they never will.
    pub(crate) fn read_afresh(&mut self, cx: &mut Context<FileTab>) -> oneshot::Receiver<()> {
        let (landed, landing) = oneshot::channel();
        self.read_telling(Some(landed), cx);
        landing
    }

    fn read_telling(&mut self, landed: Option<oneshot::Sender<()>>, cx: &mut Context<FileTab>) {
        self.is_read_owed = true;
        if !self.is_on_screen(cx) {
            return;
        }
        let (Some(key), Some(client)) = (self.read_key(cx), Hosts::of_worktree(&self.worktree, cx))
        else {
            return;
        };
        self.is_read_owed = false;
        self.is_git_missing = false;
        self.read_key = Some(key.clone());
        let worktree = self.worktree.to_path_buf();
        let held = self.shown.committed_object();
        let reading = client.read_file(worktree, self.path.clone(), key.order.clone(), held);
        let path = self.path.clone();
        let svg = cx.svg_renderer();
        let coloring = Coloring {
            is_waited_for: self.shows_text(),
            split_rule: key.is_for_split.then_some(FileRows::offers_split),
        };
        let last_copies = self.shown.image_copies().cloned();
        let started = Instant::now();
        self.reading = Some(cx.spawn(async move |view, cx| {
            let read = reading.await;
            let built = match read {
                Ok(read) => {
                    let (is_file_gone, change) = (read.is_file_gone, read.change);
                    let built = cx
                        .background_spawn(async move {
                            built(read, &path, last_copies.as_ref(), &svg, coloring)
                        })
                        .await;
                    Ok((built, is_file_gone, change))
                }
                Err(error) => Err(error),
            };
            let _gone = view.update(cx, |view, cx| {
                view.reading = None;
                view.read_pace.note_answered(started.elapsed(), &built);
                match built {
                    Ok(((built, lines_to_color), is_file_gone, change))
                        if view.read_key.as_ref() == Some(&key) =>
                    {
                        view.note_change(change, &built, is_file_gone);
                        view.change_since = Some(key.order.since.clone());
                        view.land(built, is_file_gone, cx);
                        if let Some(lines) = lines_to_color {
                            view.color_rows(lines, coloring.split_rule, cx);
                        }
                        if let Some(landed) = landed {
                            let _given_up = landed.send(());
                        }
                    }
                    Ok(_) => {}
                    Err(error) => view.note_read_failed(&error, cx),
                }
                if view.is_read_owed {
                    view.read_soon(cx);
                }
                cx.notify();
            });
        }));
    }

    pub(crate) fn note_read_failed(&mut self, error: &ClientError, cx: &mut Context<FileTab>) {
        log_error("reading a file tab's file", error);
        self.is_git_missing = failed_for_want_of_git(error);
        self.apply_go_to(cx);
    }

    /// The dot stays over a read git could not answer, its silence being no
    /// word that nothing changed.
    pub(super) fn note_change(
        &mut self,
        change: Option<ChangeKind>,
        built: &Built,
        is_file_gone: bool,
    ) {
        if is_file_gone {
            self.change = Some(ChangeKind::Deleted);
        } else if change.is_some() || self.is_file_gone || !built.lacks_gits_answer() {
            self.change = change;
        }
    }

    pub(super) fn land(&mut self, built: Built, is_file_gone: bool, cx: &mut Context<FileTab>) {
        let was_file_gone = std::mem::replace(&mut self.is_file_gone, is_file_gone);
        let Some(shown) = self.shown.after(built, was_file_gone, is_file_gone) else {
            return self.apply_go_to(cx);
        };
        let stepped = self.stepped_change().or_else(|| self.unread_change.take());
        let previous = self.rows().cloned();
        self.measured_columns = None;
        self.shown = shown;
        self.unread_change = None;
        self.stepped = self
            .rows()
            .and_then(|rows| stepped?.place_in(&rows.unified));
        self.carry_selection(previous.as_deref());
        self.drop_selection_of_other_layout(cx);
        if self.rows_of(&self.path).as_deref() != previous.as_deref() {
            // Its hovered and dragged rows are of the text before this one.
            self.gutter = GutterPointer::default();
        }
        let path = self.path.clone();
        self.follow_quotes(&path, previous.as_deref(), is_file_gone, cx);
        self.restore_place(cx);
        let is_new_find = self.is_new_find_awaiting_rows && self.shows_text();
        self.search_again(is_new_find, cx);
        self.apply_go_to(cx);
    }

    /// The rows shown, coloured once `lines` are parsed, unless others have
    /// landed by then.
    pub(super) fn color_rows(
        &self,
        lines: Vec<DiffLine>,
        split_rule: SplitRule,
        cx: &Context<FileTab>,
    ) {
        let Some(rows) = self.rows() else {
            return;
        };
        let rows = rows.clone();
        let coloring = color_in_background(&rows, lines, self.path.clone(), split_rule, cx);
        cx.spawn(async move |view, cx| {
            let (colored, cost) = coloring.await;
            let _gone = view.update(cx, |view, cx| {
                view.read_pace.note_further_cost(cost);
                view.land_colors(&rows, colored, cx);
            });
        })
        .detach();
    }

    pub(super) fn land_colors(
        &mut self,
        uncolored: &Arc<FileRows>,
        colored: FileRows,
        cx: &mut Context<FileTab>,
    ) {
        if !matches!(&self.shown, Shown::Text(shown) if Arc::ptr_eq(shown, uncolored)) {
            return;
        }
        let colored = Arc::new(colored);
        if let Some(measured) = &mut self.measured_columns {
            measured.take_colors(uncolored, &colored);
        }
        self.shown = Shown::Text(colored);
        cx.notify();
    }

    /// What the rows were read against.
    pub(super) fn scope_of_read(&self, cx: &App) -> ChangeScope {
        let key = self.read_key.clone().or_else(|| self.read_key(cx));
        scope_read_against(key.as_ref().map(|key| &key.order))
    }
}
