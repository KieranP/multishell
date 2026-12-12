//! `tabs find`, a file or All changes tab's find bar worked as its field,
//! Return and close are, answered with the tab described as `tabs show` does.

use gpui::{App, Context, Window};
use multishell_core::model::tabs::TabRef;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_daemon::control::{
    ControlRefusal, ControlReply, FindBarAction, control_id, wire_uuid,
};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::file_tab_requests::{
    FileTabView, ReachedFileTab, bar_refusal, reach_file_tab, refusal_to_show_reached,
};
use super::{json_reply, main_window};
use crate::files::{BarRefusal, FindBarReport};
use crate::words::t;
use crate::workspace::Workspace;
use crate::workspace_state::saved_workspace;

pub(super) fn find_in_file_tab(id: Uuid, action: &FindBarAction, cx: &mut App) -> ControlReply {
    match find(id, action, cx) {
        Ok(description) => json_reply(&description),
        Err(refusal) => ControlReply::refused(refusal),
    }
}

/// Closing needs no view on screen, so a bar left up over a tab since hidden
/// still goes.
fn find(id: Uuid, action: &FindBarAction, cx: &mut App) -> Result<Value, ControlRefusal> {
    let reached = reach_file_tab(id, cx)?;
    let handle = main_window(cx).ok_or(ControlRefusal::NoWindow {})?;
    let is_close = *action == FindBarAction::Close {};
    let refusal_to_show = if is_close {
        None
    } else {
        refusal_to_show_reached(id, &reached, cx)
    };
    handle
        .update(cx, |workspace, window, cx| {
            let view = reached.view(workspace, cx);
            let bar_text = view.as_ref().and_then(|view| view.find_bar_text(cx));
            if let Some(refusal) = refusal_to_find(action, bar_text.as_deref(), id) {
                return Err(refusal);
            }
            if let Some(refusal) = refusal_to_show {
                return Err(refusal);
            }
            // The area settles a view for the tab on the next change; the helper asks again.
            let view = view.ok_or(ControlRefusal::FileTabNotRead { id })?;
            if !is_close && let Some(refusal) = view.refusal_to_find(cx) {
                return Err(bar_refusal(refusal, id));
            }
            view.act(action, window, cx);
            describe(id, &reached, &view, cx).ok_or(ControlRefusal::NoTab { id })
        })
        .map_err(|_| ControlRefusal::NoWindow {})?
}

/// Opening needs text; the rest need the bar up, and a step its text.
fn refusal_to_find(
    action: &FindBarAction,
    bar_text: Option<&str>,
    id: Uuid,
) -> Option<ControlRefusal> {
    let text = match (action, bar_text) {
        (FindBarAction::Open { text }, _) => text.as_str(),
        (_, None) => return Some(ControlRefusal::NoFindBar { id }),
        (FindBarAction::Close {}, Some(_)) => return None,
        (FindBarAction::Next {} | FindBarAction::Previous {}, Some(text)) => text,
    };
    text.is_empty().then_some(ControlRefusal::NoFindText { id })
}

impl FileTabView {
    fn find_bar_text(&self, cx: &App) -> Option<String> {
        match self {
            FileTabView::File(view) => view.read(cx).find_bar_text().map(str::to_owned),
            FileTabView::AllChanges(view) => view.read(cx).find_bar_text().map(str::to_owned),
        }
    }

    fn refusal_to_find(&self, cx: &App) -> Option<BarRefusal> {
        match self {
            FileTabView::File(view) => view.read(cx).refusal_to_act_on_rows(),
            FileTabView::AllChanges(view) => view.read(cx).refusal_to_find(),
        }
    }

    fn act(&self, action: &FindBarAction, window: &mut Window, cx: &mut Context<Workspace>) {
        match self {
            FileTabView::File(view) => view.update(cx, |view, cx| match action {
                FindBarAction::Open { text } => view.find_from_helper(text, window, cx),
                FindBarAction::Next {} => view.step_find(CycleDirection::Next, cx),
                FindBarAction::Previous {} => view.step_find(CycleDirection::Previous, cx),
                FindBarAction::Close {} => view.close_find(window, cx),
            }),
            FileTabView::AllChanges(view) => view.update(cx, |view, cx| match action {
                FindBarAction::Open { text } => view.find_from_helper(text, window, cx),
                FindBarAction::Next {} => view.step_find(CycleDirection::Next, cx),
                FindBarAction::Previous {} => view.step_find(CycleDirection::Previous, cx),
                FindBarAction::Close {} => view.close_find(window, cx),
            }),
        }
    }
}

fn describe(id: Uuid, reached: &ReachedFileTab, view: &FileTabView, cx: &App) -> Option<Value> {
    let workspace = saved_workspace(cx)?;
    let (shows, title) = match workspace.tab_ref(reached.tab)? {
        TabRef::File(file) => {
            let is_deleted = match view {
                FileTabView::File(view) => view.read(cx).is_file_gone(),
                FileTabView::AllChanges(_) => false,
            };
            let shows = Shows::File {
                path: &file.path,
                is_deleted,
            };
            (shows, workspace.file_tab_title(file))
        }
        TabRef::AllChanges(_) => (Shows::AllChanges, t!("all-changes-tab-title")),
        TabRef::Terminal(_) => return None,
    };
    let find = match view {
        FileTabView::File(view) => view.read(cx).find_bar_report(),
        FileTabView::AllChanges(view) => view.read(cx).find_bar_report(),
    };
    Some(tab_description(&FileTabFacts {
        id,
        shows,
        worktree: &reached.worktree,
        title,
        is_shown: reached.is_in_front,
        find,
    }))
}

enum Shows<'a> {
    File { path: &'a str, is_deleted: bool },
    AllChanges,
}

struct FileTabFacts<'a> {
    id: Uuid,
    shows: Shows<'a>,
    worktree: &'a WorktreeId,
    title: String,
    /// In front of its group.
    is_shown: bool,
    find: Option<FindBarReport>,
}

/// As the Swift app's `tabs show` printed a file or All changes tab, a
/// field it had no value for left out.
fn tab_description(facts: &FileTabFacts) -> Value {
    let kind = match facts.shows {
        Shows::File { .. } => "file",
        Shows::AllChanges => "all-changes",
    };
    let mut description = Map::new();
    description.insert("id".to_owned(), json!(wire_uuid::text(facts.id)));
    description.insert("kind".to_owned(), json!(kind));
    description.insert(
        "worktree".to_owned(),
        json!(control_id::worktree(&facts.worktree.display().to_string())),
    );
    description.insert("title".to_owned(), json!(facts.title));
    description.insert("isShown".to_owned(), json!(facts.is_shown));
    if let Shows::File { path, is_deleted } = facts.shows {
        description.insert("path".to_owned(), json!(path));
        description.insert("isDeleted".to_owned(), json!(is_deleted));
    }
    if let Some(find) = &facts.find {
        description.insert("find".to_owned(), find_description(find));
    }
    Value::Object(description)
}

fn find_description(find: &FindBarReport) -> Value {
    let mut description = Map::new();
    description.insert("text".to_owned(), json!(find.text));
    if let Some(total) = find.total {
        description.insert("total".to_owned(), json!(total));
    }
    if let Some(selected) = find.selected {
        description.insert("selected".to_owned(), json!(selected));
    }
    Value::Object(description)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_needs_text_and_the_rest_need_the_bar_up_and_a_step_its_text() {
        let id = Uuid::from_u128(1);
        let open = |text: &str| FindBarAction::Open {
            text: text.to_owned(),
        };
        let no_bar = Some(ControlRefusal::NoFindBar { id });
        let no_text = Some(ControlRefusal::NoFindText { id });

        assert_eq!(refusal_to_find(&open("x"), None, id), None);
        assert_eq!(refusal_to_find(&open(""), Some("x"), id), no_text);
        assert_eq!(refusal_to_find(&FindBarAction::Next {}, None, id), no_bar);
        assert_eq!(refusal_to_find(&FindBarAction::Close {}, None, id), no_bar);
        assert_eq!(
            refusal_to_find(&FindBarAction::Previous {}, Some(""), id),
            no_text
        );
        assert_eq!(
            refusal_to_find(&FindBarAction::Close {}, Some(""), id),
            None
        );
        assert_eq!(
            refusal_to_find(&FindBarAction::Next {}, Some("x"), id),
            None
        );
    }

    #[test]
    fn a_file_tab_with_its_bar_up_is_described_as_the_swift_app_printed_it() {
        let worktree = WorktreeId::from("/repo");
        let facts = FileTabFacts {
            id: Uuid::from_u128(0xABCD),
            shows: Shows::File {
                path: "lib/user.rb",
                is_deleted: false,
            },
            worktree: &worktree,
            title: "user.rb".to_owned(),
            is_shown: true,
            find: Some(FindBarReport {
                text: "new".to_owned(),
                total: Some(2),
                selected: Some(0),
            }),
        };

        let printed = json_reply(&tab_description(&facts)).output;

        let expected = format!(
            "{{\n  \"find\" : {{\n    \"selected\" : 0,\n    \"text\" : \"new\",\n    \
             \"total\" : 2\n  }},\n  \"id\" : \"00000000-0000-0000-0000-00000000ABCD\",\n  \
             \"isDeleted\" : false,\n  \"isShown\" : true,\n  \"kind\" : \"file\",\n  \
             \"path\" : \"lib/user.rb\",\n  \"title\" : \"user.rb\",\n  \
             \"worktree\" : \"{}\"\n}}",
            control_id::worktree("/repo")
        );
        assert_eq!(printed.as_deref(), Some(expected.as_str()));
    }

    #[test]
    fn an_all_changes_tab_uncounted_or_with_its_bar_down_leaves_those_fields_out() {
        let worktree = WorktreeId::from("/repo");
        let uncounted = FileTabFacts {
            id: Uuid::from_u128(1),
            shows: Shows::AllChanges,
            worktree: &worktree,
            title: "All changes".to_owned(),
            is_shown: false,
            find: Some(FindBarReport {
                text: "x".to_owned(),
                total: None,
                selected: None,
            }),
        };

        let described = tab_description(&uncounted);

        assert_eq!(described["kind"], "all-changes");
        assert_eq!(described["find"], json!({ "text": "x" }));
        assert!(described.get("path").is_none());
        assert!(described.get("isDeleted").is_none());
        let closed = tab_description(&FileTabFacts {
            find: None,
            ..uncounted
        });
        assert!(closed.get("find").is_none());
    }
}
