//! `ui menu`: the menu bar's items, and choosing one by its titles.

use gpui::App;
use multishell_daemon::control::{ControlRefusal, ControlReply};
use serde_json::json;

use super::json_reply;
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

/// As a click on the item would; a greyed one is refused.
pub(super) fn perform_menu_item(path: &[String], cx: &mut App) -> ControlReply {
    let asked = path.join(" > ");
    let items = menu_items_now(cx);
    match menu_item_at(path, &items) {
        None => ControlReply::refused(ControlRefusal::NoMenuItem { path: asked }),
        Some(item) if !item.can_act => {
            ControlReply::refused(ControlRefusal::MenuItemDisabled { path: asked })
        }
        Some(item) => {
            perform(item.command.clone(), cx);
            ControlReply::done()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::tests::{store_with_one_project, window_over};
    use crate::workspace_state::saved_workspace;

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
