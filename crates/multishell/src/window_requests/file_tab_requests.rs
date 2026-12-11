//! `tabs open-file` and `tabs open-all-changes`: a tab made or turned to in
//! its worktree, which need not be the one shown.

use gpui::App;
use multishell_core::model::tabs::TabId;
use multishell_daemon::control::{ControlRefusal, ControlReply, wire_uuid};
use multishell_daemon::{Client, WindowAsk};
use serde_json::json;

use super::{json_reply, known_worktree};
use crate::workspace::open_file_tab_for_helper;
use crate::workspace_state::change;

/// Replied once the worktree's host has judged the file.
pub(super) fn open_file_tab(
    worktree_id: String,
    path: String,
    ask: WindowAsk,
    client: Client,
    cx: &mut App,
) {
    let worktree = match known_worktree(&worktree_id, cx) {
        Ok(worktree) => worktree,
        Err(refusal) => {
            return client.answer_window_request(ask, ControlReply::refused(refusal));
        }
    };
    let opening = open_file_tab_for_helper(&worktree, &path, cx);
    cx.spawn(async move |cx| {
        let opened = opening.await;
        let reply = cx.update(|cx| match opened {
            Some(tab) => tab_reply(tab),
            None => ControlReply::refused(unopened_file_refusal(
                known_worktree(&worktree_id, cx).is_ok(),
                worktree_id,
                path,
            )),
        });
        client.answer_window_request(ask, reply);
    })
    .detach();
}

/// The worktree removed while its host judged the file is named, not the file.
fn unopened_file_refusal(
    is_worktree_kept: bool,
    worktree_id: String,
    path: String,
) -> ControlRefusal {
    if is_worktree_kept {
        ControlRefusal::FileNotOpenable { path }
    } else {
        ControlRefusal::NoWorktree { id: worktree_id }
    }
}

pub(super) fn open_all_changes_tab(worktree_id: &str, cx: &mut App) -> ControlReply {
    let opened = known_worktree(worktree_id, cx).and_then(|worktree| {
        change(cx, |store| store.open_all_changes_tab(&worktree))
            .flatten()
            .map(|tab| tab.id)
            .ok_or_else(|| ControlRefusal::NoWorktree {
                id: worktree_id.to_owned(),
            })
    });
    match opened {
        Ok(tab) => tab_reply(tab),
        Err(refusal) => ControlReply::refused(refusal),
    }
}

fn tab_reply(tab: TabId) -> ControlReply {
    json_reply(&json!({ "tab": wire_uuid::text(tab.uuid()) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_left_unopened_is_refused_by_its_path_unless_its_worktree_went_meanwhile() {
        assert_eq!(
            unopened_file_refusal(true, "w-1".to_owned(), "a.pdf".to_owned()),
            ControlRefusal::FileNotOpenable {
                path: "a.pdf".to_owned()
            }
        );
        assert_eq!(
            unopened_file_refusal(false, "w-1".to_owned(), "a.pdf".to_owned()),
            ControlRefusal::NoWorktree {
                id: "w-1".to_owned()
            }
        );
    }

    #[test]
    fn a_tab_is_answered_as_the_swift_app_printed_it() {
        let tab = TabId::from_uuid(uuid::Uuid::from_u128(0xABCD));
        assert_eq!(
            tab_reply(tab).output.as_deref(),
            Some("{\n  \"tab\" : \"00000000-0000-0000-0000-00000000ABCD\"\n}")
        );
    }
}
