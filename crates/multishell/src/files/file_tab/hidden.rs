//! What a tab out of front asks of its file: whether it is there, for the title's strike, and
//! how it changed, for the strip's dot. See docs/design/files/file-tabs.md.

use gpui::{Context, Task};
use multishell_git::ChangeKind;

use super::super::file_reads::read_order;
use super::FileTab;
use crate::app::log_error;
use crate::hosts::Hosts;
use crate::workspace::{reads_shown_tabs, worktree_in_view};

impl FileTab {
    /// A hidden tab reads nothing, but its title follows its file both ways.
    pub(super) fn look_for_hidden_file(&mut self, cx: &mut Context<FileTab>) {
        if self.is_on_screen(cx) {
            return;
        }
        let Some(client) = Hosts::of_worktree(&self.worktree, cx) else {
            return;
        };
        let looking = client.is_file_gone(self.worktree.to_path_buf(), self.path.clone());
        self.looking = Some(cx.spawn(async move |view, cx| match looking.await {
            Ok(is_gone) => {
                let _gone = view.update(cx, |view, cx| view.hear_hidden_file(is_gone, cx));
            }
            Err(error) => log_error("looking for a hidden tab's file", &error),
        }));
    }

    fn hear_hidden_file(&mut self, is_gone: bool, cx: &mut Context<FileTab>) {
        if self.is_on_screen(cx) || self.is_file_gone == is_gone {
            return;
        }
        if !is_gone {
            return self.read_hidden_file(cx);
        }
        self.is_file_gone = true;
        self.is_read_owed = true;
        self.change = Some(ChangeKind::Deleted);
        cx.notify();
    }

    /// Whether a gone file is back, which only git tells from a case-only
    /// rename on a disk that ignores case, and the dot it then has.
    fn read_hidden_file(&mut self, cx: &mut Context<FileTab>) {
        if let Some(reading) = self.hidden_read(cx) {
            self.looking = Some(reading);
        }
    }

    fn hidden_read(&self, cx: &Context<FileTab>) -> Option<Task<()>> {
        let order = read_order(&self.worktree, cx)?;
        let client = Hosts::of_worktree(&self.worktree, cx)?;
        let (worktree, held) = (self.worktree.to_path_buf(), self.shown.committed_object());
        let reading = client.read_file(worktree, self.path.clone(), order, held);
        Some(cx.spawn(async move |view, cx| match reading.await {
            Ok(read) => {
                let _gone = view.update(cx, |view, cx| {
                    view.hear_hidden_read(read.is_file_gone, read.change, cx);
                });
            }
            Err(error) => log_error("reading a hidden tab's file", &error),
        }))
    }

    fn hear_hidden_read(
        &mut self,
        is_gone: bool,
        change: Option<ChangeKind>,
        cx: &mut Context<FileTab>,
    ) {
        if self.is_on_screen(cx) || is_gone {
            return;
        }
        self.is_file_gone = false;
        self.is_read_owed = true;
        self.change = change;
        if !self.is_in_front {
            // The rows kept are the deleted file's, not those of what came back.
            self.let_go_of_rows();
        }
        cx.notify();
    }

    /// A dot out of front counts from the scope and base chosen too, once its
    /// strip is in view.
    pub(super) fn recount_hidden_change(&mut self, cx: &mut Context<FileTab>) {
        let is_strip_in_view = reads_shown_tabs(cx) && worktree_in_view(cx) == Some(&self.worktree);
        if self.is_in_front || self.is_file_gone || !is_strip_in_view {
            return;
        }
        let Some(key) = self.read_key(cx) else {
            return;
        };
        if self
            .change_since
            .as_ref()
            .is_none_or(|since| *since == key.order.since)
        {
            return;
        }
        self.change_since = Some(key.order.since);
        self.recounting = self.hidden_read(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::diff::diff_rows::tests::patched_rows;
    use super::super::super::notice::Notice;
    use super::super::tests::{show_rows, shown_tab};
    use super::super::{Built, Shown};
    use super::*;

    #[gpui::test]
    fn a_hidden_tab_is_struck_as_its_file_goes_and_not_once_it_is_back(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);
        view.update(cx, |view, cx| {
            view.set_in_front(true, cx);
            view.set_in_front(false, cx);
        });

        view.update(cx, |view, cx| view.hear_hidden_file(true, cx));
        view.read_with(cx, |view, _| {
            assert!(view.is_file_gone() && view.is_read_owed);
            assert_eq!(view.change(), Some(ChangeKind::Deleted));
        });

        view.update(cx, |view, cx| view.hear_hidden_read(false, None, cx));
        view.read_with(cx, |view, _| {
            assert!(!view.is_file_gone() && view.is_read_owed);
            assert_eq!(view.change(), None);
        });
    }

    #[gpui::test]
    fn a_gone_files_kept_rows_go_once_a_read_behind_another_tab_finds_it_back(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);
        view.update(cx, |view, cx| view.set_in_front(true, cx));
        show_rows(&view, &[" a", "+b"], cx);
        view.update(cx, |view, cx| {
            view.land(Built::Text(patched_rows(&["-a"])), true, cx);
            view.set_in_front(false, cx);
            view.hear_hidden_file(true, cx);
        });
        assert!(view.read_with(cx, |view, _| view.is_file_gone()));

        view.update(cx, |view, cx| {
            view.hear_hidden_file(false, cx);
            view.hear_hidden_read(true, Some(ChangeKind::Deleted), cx);
        });
        view.read_with(cx, |view, _| {
            assert!(view.is_file_gone());
            assert!(matches!(view.shown, Shown::Text(_)));
        });

        view.update(cx, |view, cx| view.hear_hidden_read(false, None, cx));

        view.read_with(cx, |view, _| {
            assert!(!view.is_file_gone());
            assert!(matches!(view.shown, Shown::Nothing));
        });
    }

    #[gpui::test]
    fn an_answer_on_a_hidden_file_heard_once_its_tab_is_shown_is_left_to_its_read(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);
        view.update(cx, |view, cx| {
            view.set_in_front(true, cx);
            view.hear_hidden_file(true, cx);
        });

        assert!(!view.read_with(cx, |view, _| view.is_file_gone()));
    }

    #[gpui::test]
    fn text_that_turns_into_a_notice_or_comes_back_while_hidden_lets_its_columns_go(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);
        let holds_columns = |view: &FileTab| view.measured_columns.is_some();
        assert!(view.read_with(cx, |view, _| holds_columns(view)));

        let after_a_notice = view.update(cx, |view, cx| {
            view.land(Built::Notice(Notice::too_large(5)), false, cx);
            holds_columns(view)
        });
        show_rows(&view, &[" kept"], cx);
        let after_a_return = view.update(cx, |view, cx| {
            assert!(holds_columns(view));
            view.is_file_gone = true;
            view.hear_hidden_read(false, None, cx);
            holds_columns(view)
        });

        assert_eq!((after_a_notice, after_a_return), (false, false));
    }
}
