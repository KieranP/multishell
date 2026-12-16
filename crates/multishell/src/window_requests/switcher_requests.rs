//! `ui switcher`, answered as a person's keys would be:
//! Cmd+P where it is shut, then the scope bar, the field, an arrow and Return.

use gpui::{App, Task};
use multishell_core::model::tabs::TabId;
use multishell_daemon::control::{ControlRefusal, ControlReply, QuickSwitcherOrder, control_id};
use multishell_daemon::{Client, WindowAsk};

use super::{alert_answer, json_reply, main_window, no_window, not_ready};
use crate::detail_cover::{DetailCover, shown_cover};
use crate::files_panel::FileOpening;
use crate::quick_switcher::{SwitcherChoice, SwitcherScope, switcher_listing};
use crate::workspace::open_file_tab_for_helper;
use crate::workspace_state::saved_workspace;

/// Answered once the files it lists have been read, so it lists or chooses
/// what a person would see.
pub(super) fn quick_switcher(
    order: QuickSwitcherOrder,
    ask: WindowAsk,
    client: Client,
    cx: &mut App,
) {
    let scope = match order.scope.as_deref().map(SwitcherScope::from_command_name) {
        Some(None) => {
            let refusal = ControlRefusal::NoSwitcherScope {
                name: order.scope.clone().unwrap_or_default(),
                scopes: SwitcherScope::ALL
                    .map(|scope| scope.command_name().to_owned())
                    .to_vec(),
            };
            return client.answer_window_request(ask, ControlReply::refused(refusal));
        }
        Some(scope) => scope,
        None => None,
    };
    let Some(handle) = main_window(cx) else {
        return client.answer_window_request(ask, no_window());
    };
    let opened = handle.update(cx, |workspace, window, cx| {
        if !workspace.show_quick_switcher(scope, window, cx) {
            return None;
        }
        let switcher = workspace.quick_switcher()?.clone();
        Some(switcher.update(cx, |switcher, cx| {
            if let Some(text) = &order.text {
                switcher.type_text(text, cx);
            }
            switcher.files_landed(cx)
        }))
    });
    let waiting = match opened {
        Ok(Some(waiting)) => waiting,
        Ok(None) => {
            let refusal = ControlRefusal::QuickSwitcherClosed {};
            return client.answer_window_request(ask, ControlReply::refused(refusal));
        }
        Err(_) => return client.answer_window_request(ask, no_window()),
    };
    cx.spawn(async move |cx| {
        if let Some(waiting) = waiting {
            let _closed = waiting.await;
        }
        let answered = cx.update(|cx| {
            handle
                .update(cx, |workspace, window, cx| {
                    let Some(switcher) = workspace.quick_switcher().cloned() else {
                        return Answer::Now(ControlReply::refused(
                            ControlRefusal::QuickSwitcherClosed {},
                        ));
                    };
                    let (scope, text, results) = switcher.update(cx, |switcher, cx| {
                        if let Some(step) = order.step {
                            switcher.step_selection(step, cx);
                        }
                        let results = switcher.results(cx);
                        (switcher.scope(), switcher.text().to_owned(), results)
                    });
                    if !order.chooses_selected {
                        return Answer::Now(json_reply(&switcher_listing(scope, &text, &results)));
                    }
                    let Some(target) = results.selection else {
                        return Answer::Now(ControlReply::refused(
                            ControlRefusal::NoSwitcherRow {},
                        ));
                    };
                    let choice = workspace.choose_switcher_row(target, window, cx);
                    answer_to(choice, cx)
                })
                .unwrap_or_else(|_| Answer::Now(no_window()))
        });
        let reply = match answered {
            Answer::Now(reply) => reply,
            Answer::OnceOpened {
                file,
                opening,
                chosen_over,
            } => {
                let is_opened = opening.await.is_some();
                if is_opened {
                    let _closed = handle.update(cx, |workspace, _, cx| {
                        workspace.uncover_chosen_file(&file.worktree, chosen_over, cx);
                    });
                }
                cx.update(|cx| {
                    let is_worktree_kept = saved_workspace(cx)
                        .is_some_and(|workspace| workspace.worktree(&file.worktree).is_some());
                    chosen_file_reply(is_opened, is_worktree_kept, file.path)
                })
            }
        };
        client.answer_window_request(ask, reply);
    })
    .detach();
}

/// A file row is answered once its host has judged the file.
enum Answer {
    Now(ControlReply),
    OnceOpened {
        file: FileOpening,
        opening: Task<Option<TabId>>,
        chosen_over: Option<DetailCover>,
    },
}

/// What a click would do nothing over is the request's refusal. A file opens
/// by the helper's rule, so a PDF is refused rather than opened in its app.
fn answer_to(choice: SwitcherChoice, cx: &mut App) -> Answer {
    let refusal = match choice {
        SwitcherChoice::Done => return Answer::Now(ControlReply::done()),
        SwitcherChoice::OpeningFile(file) => {
            let opening = open_file_tab_for_helper(&file.worktree, &file.path, cx);
            return Answer::OnceOpened {
                file,
                opening,
                chosen_over: shown_cover(cx),
            };
        }
        SwitcherChoice::NoMenuItem(path) => ControlRefusal::NoMenuItem {
            path: path.join(" > "),
        },
        SwitcherChoice::MenuItemDisabled(path) => ControlRefusal::MenuItemDisabled {
            path: path.join(" > "),
        },
        SwitcherChoice::ProjectWithNoWorktree(id) => ControlRefusal::ProjectWithNoWorktree {
            id: control_id::project(&id.display().to_string()),
        },
        SwitcherChoice::RowGone => ControlRefusal::SwitcherRowGone {},
        SwitcherChoice::WorktreeNotReady(id) => not_ready(&id),
        SwitcherChoice::FolderRefused(words) => alert_answer(words),
    };
    Answer::Now(ControlReply::refused(refusal))
}

/// A file row once its host judged the file: refused where no tab opened.
fn chosen_file_reply(is_opened: bool, is_worktree_kept: bool, path: String) -> ControlReply {
    match (is_opened, is_worktree_kept) {
        (true, _) => ControlReply::done(),
        (false, true) => ControlReply::refused(ControlRefusal::FileNotOpenable { path }),
        (false, false) => ControlReply::refused(ControlRefusal::SwitcherRowGone {}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chosen_file_that_opens_no_tab_is_refused_by_its_path_unless_its_worktree_went() {
        assert_eq!(
            chosen_file_reply(true, true, "a.rs".to_owned()),
            ControlReply::done()
        );
        assert_eq!(
            chosen_file_reply(false, true, "docs/a.pdf".to_owned()),
            ControlReply::refused(ControlRefusal::FileNotOpenable {
                path: "docs/a.pdf".to_owned()
            })
        );
        assert_eq!(
            chosen_file_reply(false, false, "a.rs".to_owned()),
            ControlReply::refused(ControlRefusal::SwitcherRowGone {})
        );
    }
}
