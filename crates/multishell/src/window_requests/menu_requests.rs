//! `ui menu`: the menu bar's items, and choosing one by its titles.

use gpui::App;
use multishell_daemon::control::{ControlRefusal, ControlReply};
use serde_json::json;

use super::{json_reply, reply_unless_alerted};
use crate::menus::{ListedMenuItem, menu_item_at, menu_items_now, perform};

pub(super) fn list_menu_items(cx: &mut App) -> ControlReply {
    let items: Vec<_> = menu_items_now(cx).iter().map(described).collect();
    json_reply(&json!(items))
}

fn described(item: &ListedMenuItem) -> serde_json::Value {
    let mut described = json!({
        "path": item.path,
        "isEnabled": item.can_act,
        "isChecked": item.is_checked,
    });
    if let Some(shortcut) = &item.shortcut {
        described["shortcut"] = json!(shortcut);
    }
    described
}

/// As a click on the item would; a greyed one is refused, and an alert the item
/// raises at once is the answer.
pub(super) fn perform_menu_item(path: &[String], cx: &mut App) -> ControlReply {
    let asked = path.join(" > ");
    let items = menu_items_now(cx);
    match menu_item_at(path, &items) {
        None => ControlReply::refused(ControlRefusal::NoMenuItem { path: asked }),
        Some(item) if !item.can_act => {
            ControlReply::refused(ControlRefusal::MenuItemDisabled { path: asked })
        }
        Some(item) => {
            let act = |cx: &mut App| {
                perform(item.command.clone(), cx);
                ControlReply::done()
            };
            reply_unless_alerted(act, cx)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui::TestAppContext;
    use multishell_core::model::settings::ProjectAction;

    use super::*;
    use crate::agent_launch::hear_that_no_agent_is_installed;
    use crate::workspace::tests::{store_with_one_project, window_over};
    use crate::workspace_state::saved_workspace;
    use crate::worktrees::lose_folder_for_test;

    const REPOSITORY: &str = "/repos/demo";

    fn titles(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn a_greyed_item_and_one_no_menu_has_are_refused_by_name_and_another_is_chosen() {
        let (_folder, store) = store_with_one_project();
        let (cx, _window) = window_over(store);
        let refusal = |words: &[&str]| {
            cx.update(|cx| perform_menu_item(&titles(words), cx))
                .refusal
        };
        assert_eq!(
            refusal(&["File", "Close Tab"]),
            Some(ControlRefusal::MenuItemDisabled {
                path: "File > Close Tab".to_owned()
            })
        );
        assert_eq!(
            refusal(&["File", "Nothing"]),
            Some(ControlRefusal::NoMenuItem {
                path: "File > Nothing".to_owned()
            })
        );
        assert_eq!(refusal(&["View", "Show Hidden Files"]), None);
        assert!(!cx.update(|cx| saved_workspace(cx).unwrap().shows_ignored_files));
    }

    fn window_whose_worktrees_folder_is_missing() -> (tempfile::TempDir, TestAppContext) {
        let repository = Path::new(REPOSITORY);
        let (folder, mut store) = store_with_one_project();
        store.open_tab(repository, None, None).unwrap();
        store.select_worktree(Some(repository));
        store.set_preferred_editor(Some("zed"));
        let project = store.workspace().project(repository).unwrap();
        let mut settings = project.settings.clone();
        settings.actions = vec![ProjectAction::new("Serve", "npm run dev")];
        store.set_project_settings(repository, settings);
        let (cx, _window) = window_over(store);
        cx.run_until_parked();
        cx.update(|cx| lose_folder_for_test(REPOSITORY, cx));
        (folder, cx)
    }

    #[test]
    fn an_item_that_needs_a_missing_folder_is_answered_with_the_alerts_words_and_none_goes_up() {
        let (_folder, cx) = window_whose_worktrees_folder_is_missing();
        for item in [
            &["File", "New Tab"][..],
            &["File", "New Shell Tab"],
            &["File", "New Agent Tab"],
            &["File", "Open in Editor"],
            &["Terminal", "Split Right"],
            &["Terminal", "Split Down"],
            &["Terminal", "Actions", "Serve"],
        ] {
            let reply = cx.update(|cx| perform_menu_item(&titles(item), cx));
            cx.run_until_parked();

            let Some(ControlRefusal::Alert { title, message }) = reply.refusal else {
                panic!("{item:?}: {reply:?}");
            };
            assert_eq!(title, "Worktree directory is missing", "{item:?}");
            assert!(message.contains(REPOSITORY), "{item:?}: {message}");
            assert!(!cx.has_pending_prompt(), "{item:?}");
        }
        assert_eq!(
            cx.update(|cx| saved_workspace(cx).unwrap().sessions.len()),
            1
        );
    }

    #[test]
    fn an_item_whose_pane_lacks_its_agent_is_answered_with_that_once_and_none_goes_up() {
        for item in [&["File", "New Agent Tab"][..], &["File", "New Tab"]] {
            let (_folder, mut store) = store_with_one_project();
            store.open_tab(Path::new(REPOSITORY), None, None).unwrap();
            store.select_worktree(Some(Path::new(REPOSITORY)));
            store.set_preferred_agent(Some("claude"));
            store.set_auto_starts_agent(true);
            let (cx, _window) = window_over(store);
            cx.run_until_parked();
            cx.update(hear_that_no_agent_is_installed);
            let choose = || {
                let reply = cx.update(|cx| perform_menu_item(&titles(item), cx));
                cx.run_until_parked();
                assert!(!cx.has_pending_prompt(), "{item:?}");
                reply
            };

            let first = choose();
            let second = choose();

            assert!(
                matches!(&first.refusal, Some(ControlRefusal::Alert { title, .. })
                    if title == "Claude Code is not installed"),
                "{item:?}: {first:?}"
            );
            assert_eq!(second, ControlReply::done(), "{item:?}");
            assert_eq!(
                cx.update(|cx| saved_workspace(cx).unwrap().sessions.len()),
                3,
                "{item:?}"
            );
        }
    }

    #[test]
    fn a_click_after_a_request_was_refused_still_raises_its_alert() {
        let (_folder, cx) = window_whose_worktrees_folder_is_missing();
        let new_tab = titles(&["File", "New Tab"]);
        cx.update(|cx| perform_menu_item(&new_tab, cx));

        cx.update(|cx| {
            let items = menu_items_now(cx);
            let command = menu_item_at(&new_tab, &items).unwrap().command.clone();
            perform(command, cx);
        });
        cx.run_until_parked();

        let (title, _message) = cx.pending_prompt().unwrap();
        assert_eq!(title, "Worktree directory is missing");
        cx.simulate_prompt_answer("OK");
        cx.run_until_parked();
        assert!(!cx.has_pending_prompt());
    }

    #[test]
    fn opening_in_an_editor_with_none_chosen_is_answered_with_the_alerts_words() {
        let (_folder, mut store) = store_with_one_project();
        store.select_worktree(Some(Path::new(REPOSITORY)));
        let (cx, _window) = window_over(store);

        let reply = cx.update(|cx| perform_menu_item(&titles(&["File", "Open in Editor"]), cx));
        cx.run_until_parked();

        assert!(
            matches!(&reply.refusal, Some(ControlRefusal::Alert { title, .. })
                if *title == crate::words::t!("error-no-editor-title")),
            "{reply:?}"
        );
        assert!(!cx.has_pending_prompt());
    }

    #[test]
    fn a_listed_item_names_its_keys_only_where_it_has_some() {
        let mut item = ListedMenuItem {
            path: titles(&["View", "Files Pane"]),
            command: crate::menus::MenuCommand::HiddenFiles,
            shortcut: Some("⇧⌘F".to_owned()),
            can_act: true,
            is_checked: false,
            is_in_app_menu: false,
        };
        assert_eq!(
            described(&item),
            json!({
                "path": ["View", "Files Pane"],
                "isEnabled": true,
                "isChecked": false,
                "shortcut": "⇧⌘F",
            })
        );
        item.shortcut = None;
        assert_eq!(described(&item).get("shortcut"), None);
    }
}
