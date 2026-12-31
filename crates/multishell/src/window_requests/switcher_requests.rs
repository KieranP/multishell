//! `ui switcher`, answered as a person's keys would be:
//! Cmd+P where it is shut, then the scope bar, the field, an arrow and Return.

use gpui::{App, Task, WindowHandle};
use multishell_core::model::tabs::TabId;
use multishell_core::shared::command_word::CommandWord;
use multishell_daemon::control::{ControlRefusal, ControlReply, QuickSwitcherOrder, control_id};
use tokio::sync::oneshot;

use super::pending_answer::PendingAnswer;
use super::{json_reply, no_window, unless_alerted};
use crate::detail_cover::{DetailCover, shown_cover};
use crate::files_panel::FileOpening;
use crate::menus::perform_for_helper;
use crate::quick_switcher::{SwitcherChoice, SwitcherScope, SwitcherTarget, switcher_listing};
use crate::workspace::{Workspace, open_file_tab_for_helper, workspace_window};
use crate::workspace_state::is_worktree_listed;

/// Answered once the files it lists have been read, so it lists or chooses
/// what a person would see.
pub(super) fn quick_switcher(order: QuickSwitcherOrder, pending: PendingAnswer, cx: &mut App) {
    let opened = opened_switcher(&order, cx);
    pending.answer_with(cx, async move |cx| {
        let (handle, waiting) = opened?;
        if let Some(waiting) = waiting {
            let _closed = waiting.await;
        }
        let answered = cx.update(|cx| {
            let chosen = handle
                .update(cx, |workspace, _, cx| {
                    let Some(switcher) = workspace.quick_switcher().cloned() else {
                        return Err(ControlReply::refused(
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
                        return Err(json_reply(&switcher_listing(scope, &text, &results)));
                    }
                    results
                        .selection
                        .ok_or_else(|| ControlReply::refused(ControlRefusal::NoSwitcherRow {}))
                })
                .unwrap_or_else(|_| Err(no_window()));
            match chosen {
                Ok(target) => choose_row(target, handle, cx),
                Err(reply) => Answer::Now(reply),
            }
        });
        Ok(match answered {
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
                    let is_worktree_kept = is_worktree_listed(&file.worktree, cx);
                    chosen_file_reply(is_opened, is_worktree_kept, file.path)
                })
            }
        })
    });
}

type MainWindow = WindowHandle<Workspace>;

/// Typed into, and with the files it is still reading to wait for.
fn opened_switcher(
    order: &QuickSwitcherOrder,
    cx: &mut App,
) -> Result<(MainWindow, Option<oneshot::Receiver<()>>), ControlRefusal> {
    let scope = match order.scope.as_deref().map(SwitcherScope::from_word) {
        Some(None) => {
            return Err(ControlRefusal::NoSwitcherScope {
                name: order.scope.clone().unwrap_or_default(),
                scopes: SwitcherScope::ALL
                    .iter()
                    .copied()
                    .map(|scope| scope.word().to_owned())
                    .collect(),
            });
        }
        Some(scope) => scope,
        None => None,
    };
    let handle = workspace_window(cx).ok_or(ControlRefusal::NoWindow {})?;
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
    let waiting = opened
        .map_err(|_| ControlRefusal::NoWindow {})?
        .ok_or(ControlRefusal::QuickSwitcherClosed {})?;
    Ok((handle, waiting))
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

/// As Return on the row, with what it does at once done before the answer.
fn choose_row(target: SwitcherTarget, handle: WindowHandle<Workspace>, cx: &mut App) -> Answer {
    let choose = |cx: &mut App| {
        let choice = handle.update(cx, |workspace, window, cx| {
            workspace.choose_switcher_row_as_asked(target, window, cx)
        });
        match choice {
            Ok(choice) => answer_to(choice, cx),
            Err(_) => Answer::Now(no_window()),
        }
    };
    unless_alerted(choose, cx).unwrap_or_else(|refusal| Answer::Now(ControlReply::refused(refusal)))
}

/// What a click would do nothing over is the request's refusal. A file opens
/// by the helper's rule, so a PDF is refused rather than opened in its app.
fn answer_to(choice: SwitcherChoice, cx: &mut App) -> Answer {
    let refusal = match choice {
        SwitcherChoice::Done => return Answer::Now(ControlReply::done()),
        SwitcherChoice::MenuItem(command) => {
            perform_for_helper(command, cx);
            return Answer::Now(ControlReply::done());
        }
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
            id: control_id::project(&id),
        },
        SwitcherChoice::RowGone => ControlRefusal::SwitcherRowGone {},
        SwitcherChoice::FolderRefused(words) => words.into(),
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
    use gpui::TestAppContext;
    use multishell_core::model::worktree::WorktreeId;
    use multishell_core::store::WorkspaceStore;
    use multishell_daemon::SessionSummary;
    use tempfile::TempDir;

    use super::*;
    use crate::agent_launch::hear_that_no_agent_is_installed;
    use crate::window_requests::tests::a_pane_in_each_worktree;
    use crate::workspace::tests::{REPOSITORY, store_with_one_project, window_over};
    use crate::workspace_state::saved_workspace;
    use crate::worktrees::lose_folder_for_test;

    fn choosing(
        target: SwitcherTarget,
        change: impl FnOnce(&mut WorkspaceStore),
        arrange: impl FnOnce(&mut App),
    ) -> (TempDir, ControlReply, TestAppContext) {
        let (folder, mut store) = store_with_one_project();
        change(&mut store);
        let (cx, window) = window_over(store);
        cx.run_until_parked();
        cx.update(arrange);
        let answer = cx.update(|cx| choose_row(target, window, cx));
        cx.run_until_parked();
        let Answer::Now(reply) = answer else {
            panic!("no file was chosen");
        };
        (folder, reply, cx)
    }

    fn command(titles: &[&str]) -> SwitcherTarget {
        SwitcherTarget::Command(titles.iter().map(|it| (*it).to_owned()).collect())
    }

    fn with_a_tab(store: &mut WorkspaceStore) {
        store
            .open_tab(&WorktreeId::new(REPOSITORY), None, None)
            .unwrap();
        store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
        store.set_preferred_agent(Some("claude"));
    }

    fn alert_title(reply: &ControlReply) -> Option<&str> {
        match &reply.refusal {
            Some(ControlRefusal::Alert { title, .. }) => Some(title),
            _ => None,
        }
    }

    #[test]
    fn a_command_row_that_needs_a_missing_folder_is_answered_with_the_alerts_words() {
        let (_folder, reply, cx) = choosing(command(&["File", "New Tab"]), with_a_tab, |cx| {
            lose_folder_for_test(REPOSITORY, cx);
        });

        assert_eq!(alert_title(&reply), Some("Worktree directory is missing"));
        assert!(!cx.has_pending_prompt());
    }

    #[test]
    fn a_command_row_whose_pane_lacks_its_agent_is_answered_with_the_alerts_words() {
        let (_folder, reply, cx) = choosing(
            command(&["File", "New Agent Tab"]),
            with_a_tab,
            hear_that_no_agent_is_installed,
        );

        assert_eq!(alert_title(&reply), Some("Claude Code is not installed"));
        assert!(!cx.has_pending_prompt());
        assert_eq!(
            cx.update(|cx| saved_workspace(cx).unwrap().sessions.len()),
            2
        );
    }

    #[test]
    fn a_worktree_row_whose_first_tab_lacks_its_agent_is_answered_with_the_alerts_words() {
        let (_folder, reply, cx) = choosing(
            SwitcherTarget::Worktree(WorktreeId::new(REPOSITORY)),
            |store| {
                store.select_worktree(None);
                store.set_opens_terminal_on_select(true);
                store.set_auto_starts_agent(true);
                store.set_preferred_agent(Some("claude"));
            },
            hear_that_no_agent_is_installed,
        );

        assert_eq!(alert_title(&reply), Some("Claude Code is not installed"));
        assert!(!cx.has_pending_prompt());
    }

    #[test]
    fn a_command_the_menu_refuses_leaves_the_switcher_up() {
        let no_such_item = "Terminal > Split Sideways".to_owned();
        let greyed_item = "Terminal > Split Down".to_owned();
        for (titles, expected) in [
            (
                ["Terminal", "Split Sideways"],
                ControlRefusal::NoMenuItem { path: no_such_item },
            ),
            (
                ["Terminal", "Split Down"],
                ControlRefusal::MenuItemDisabled { path: greyed_item },
            ),
        ] {
            let (_folder, store) = store_with_one_project();
            let (mut cx, window) = window_over(store);
            let is_open = window.update(&mut cx, |workspace, window, cx| {
                workspace.show_quick_switcher(Some(SwitcherScope::Commands), window, cx)
            });
            assert!(is_open.unwrap());

            let answer = cx.update(|cx| choose_row(command(&titles), window, cx));

            let Answer::Now(reply) = answer else {
                panic!("no file was chosen");
            };
            assert_eq!(reply, ControlReply::refused(expected));
            let is_up = window.read_with(&cx, |workspace, _| workspace.quick_switcher().is_some());
            assert!(is_up.unwrap(), "{titles:?}");
        }
    }

    #[test]
    fn a_paste_chosen_from_the_switcher_saves_no_image() {
        let mut opened = a_pane_in_each_worktree();
        opened.start_a_shell_in(opened.in_view, &SessionSummary::default());
        let (_scratch, drops) = opened.copy_an_image();
        let window = opened.window;
        window
            .update(&mut opened.cx, |workspace, window, cx| {
                window.activate_window();
                workspace.show_quick_switcher(Some(SwitcherScope::Commands), window, cx)
            })
            .unwrap();
        opened.cx.run_until_parked();

        let answer = opened
            .cx
            .update(|cx| choose_row(command(&["Edit", "Paste"]), window, cx));
        opened.cx.run_until_parked();

        let Answer::Now(reply) = answer else {
            panic!("no file was chosen");
        };
        assert_eq!(reply, ControlReply::done());
        assert!(!drops.exists());

        opened.choose_paste_from_the_menu_bar();
        assert!(drops.exists());
    }

    #[test]
    fn a_command_row_that_alerts_nothing_is_done_before_its_answer() {
        let (_folder, reply, cx) = choosing(
            command(&["View", "Show Hidden Files"]),
            |_| {},
            |cx| assert!(saved_workspace(cx).unwrap().shows_ignored_files),
        );

        assert_eq!(reply, ControlReply::done());
        assert!(!cx.update(|cx| saved_workspace(cx).unwrap().shows_ignored_files));
    }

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
