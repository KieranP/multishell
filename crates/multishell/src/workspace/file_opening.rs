//! A worktree's file opened as its host's daemon answers: in a tab, or in its default app. See
//! docs/design/files/file-tabs.md.

use gpui::{App, Context, Task, Window};
use multishell_core::model::tabs::TabId;
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::{ClientError, FileOpening as Opening};
use multishell_platform::{beep, open_in_default_application};

use super::Workspace;
use crate::app::log_error;
use crate::detail_cover::{DetailCover, dismiss_cover};
use crate::files::GoTo;
use crate::files_panel::FileOpening;
use crate::hosts::{Hosts, is_on_this_machine};
use crate::workspace_state::change;

impl Workspace {
    /// A text or image file opens in a tab, at the Search page's line with what it matched
    /// selected; a PDF opens in its default app on this machine. `false` where no tab opened.
    pub(super) fn open_file(
        &mut self,
        opening: FileOpening,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Task<bool> {
        let Some(Asking {
            answer: asking,
            is_on_this_machine,
        }) = ask_opening(&opening.worktree, &opening.path, cx)
        else {
            beep(cx);
            return Task::ready(false);
        };
        cx.spawn_in(window, async move |workspace, cx| {
            let answer = asking.await;
            let opened = workspace.update_in(cx, |workspace, window, cx| match answer {
                Ok(Opening::Text { path } | Opening::Image { path }) => {
                    let go_to = opening.line.map(|line| GoTo {
                        line,
                        found: opening.found.clone(),
                    });
                    workspace.show_file_tab(&opening.worktree, &path, go_to, window, cx)
                }
                answer => {
                    open_outside_tabs(answer, is_on_this_machine, cx);
                    false
                }
            });
            opened.unwrap_or(false)
        })
    }

    /// A file chosen in the switcher has its tab: its project is expanded, and
    /// the cover it was chosen over comes down. One raised since stays.
    pub(crate) fn uncover_chosen_file(
        &mut self,
        worktree: &WorktreeId,
        chosen_over: Option<DetailCover>,
        cx: &mut Context<Workspace>,
    ) {
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.reveal(worktree, cx));
        if let Some(cover) = chosen_over {
            dismiss_cover(cover, cx);
        }
    }
}

/// The daemon's answer to opening a worktree's file, and where it is asked.
struct Asking<F> {
    answer: F,
    is_on_this_machine: bool,
}

fn ask_opening(
    worktree: &WorktreeId,
    path: &str,
    cx: &App,
) -> Option<Asking<impl Future<Output = Result<Opening, ClientError>> + use<>>> {
    let client = Hosts::of_worktree(worktree, cx)?;
    Some(Asking {
        answer: client.open_file(worktree.to_path_buf(), path.to_owned()),
        is_on_this_machine: is_on_this_machine(worktree, cx),
    })
}

/// The path a tab showing `path` is kept by, a link's being its target's. The
/// path as given where its host opens no such file, or is away.
pub(crate) fn path_of_tab_showing(
    worktree: &WorktreeId,
    path: &str,
    cx: &App,
) -> impl Future<Output = String> + use<> {
    let asking = ask_opening(worktree, path, cx);
    let asked = path.to_owned();
    async move {
        match asking {
            Some(asking) => match asking.answer.await {
                Ok(Opening::Text { path } | Opening::Image { path }) => path,
                _ => asked,
            },
            None => asked,
        }
    }
}

/// A file opened from a view with no line to go to, by the Files panel's rule:
/// text or an image in its tab, a PDF in its default app on this machine.
pub(crate) fn open_file_in_tab(worktree: &WorktreeId, path: &str, cx: &mut App) {
    open_by_rule(worktree, path, Asker::Click, cx).detach();
}

/// A file the helper names, by the Files panel's rule; a PDF is refused, as
/// no one at the window asked for its app. `None` where no tab opened.
pub(crate) fn open_file_tab_for_helper(
    worktree: &WorktreeId,
    path: &str,
    cx: &mut App,
) -> Task<Option<TabId>> {
    open_by_rule(worktree, path, Asker::Helper, cx)
}

/// Only someone at the window is beeped at, or has another app opened.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asker {
    Click,
    Helper,
}

fn open_by_rule(
    worktree: &WorktreeId,
    path: &str,
    asker: Asker,
    cx: &mut App,
) -> Task<Option<TabId>> {
    let asking = ask_opening(worktree, path, cx);
    let worktree = worktree.clone();
    cx.spawn(async move |cx| {
        let Some(Asking {
            answer,
            is_on_this_machine,
        }) = asking
        else {
            if asker == Asker::Click {
                cx.update(beep);
            }
            return None;
        };
        match answer.await {
            Ok(Opening::Text { path } | Opening::Image { path }) => cx.update(|cx| {
                change(cx, |store| store.open_file_tab(&path, &worktree))
                    .flatten()
                    .map(|tab| tab.id)
            }),
            answer if asker == Asker::Click => {
                cx.update(|cx| open_outside_tabs(answer, is_on_this_machine, cx));
                None
            }
            Ok(Opening::DefaultApplication { .. } | Opening::Refused) => None,
            Err(error) => {
                log_error("opening a file", &error);
                None
            }
        }
    })
}

/// A clicked file no tab shows: a PDF in its default app, and a beep for one
/// that opens nowhere, a PDF on another host among them.
fn open_outside_tabs(answer: Result<Opening, ClientError>, is_on_this_machine: bool, cx: &mut App) {
    match answer {
        Ok(Opening::DefaultApplication { file }) if is_on_this_machine => {
            return open_in_default_application(&file, cx);
        }
        Ok(_) => {}
        Err(error) => log_error("opening a file", &error),
    }
    beep(cx);
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use multishell_platform::{beeps_for_test, default_application_opens_for_test};

    use super::*;

    #[gpui::test]
    fn a_clicked_file_that_opens_nowhere_beeps_and_a_pdf_here_opens_in_its_app(
        cx: &mut gpui::TestAppContext,
    ) {
        let pdf = || {
            Ok(Opening::DefaultApplication {
                file: PathBuf::from("/srv/app/a.pdf"),
            })
        };
        let beeps_after = |answer, is_on_this_machine, cx: &mut gpui::TestAppContext| {
            let before = cx.read(beeps_for_test);
            cx.update(|cx| open_outside_tabs(answer, is_on_this_machine, cx));
            cx.read(beeps_for_test) - before
        };

        assert_eq!(beeps_after(Ok(Opening::Refused), true, cx), 1);
        assert_eq!(beeps_after(Err(ClientError::Disconnected), true, cx), 1);
        assert_eq!(beeps_after(pdf(), false, cx), 1);
        assert_eq!(beeps_after(pdf(), true, cx), 0);
        let opened = cx.read(default_application_opens_for_test);
        assert_eq!(opened, [PathBuf::from("/srv/app/a.pdf")]);
    }

    #[gpui::test]
    fn only_a_click_on_a_file_whose_host_is_not_connected_beeps(cx: &mut gpui::TestAppContext) {
        let worktree = WorktreeId::new("/srv/app");
        cx.update(|cx| drop(open_file_tab_for_helper(&worktree, "a.txt", cx)));
        cx.run_until_parked();
        assert_eq!(cx.read(beeps_for_test), 0);

        cx.update(|cx| open_file_in_tab(&worktree, "a.txt", cx));
        cx.run_until_parked();

        assert_eq!(cx.read(beeps_for_test), 1);
    }
}
