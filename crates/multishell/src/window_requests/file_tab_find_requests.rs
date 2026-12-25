//! `tabs find`, a file or All changes tab's find bar worked as its field,
//! Return and close are, answered with the tab described as `tabs show` does.

use gpui::{App, Context, Window};
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_daemon::control::{ControlRefusal, ControlReply, FindBarAction};
use serde_json::Value;
use uuid::Uuid;

use super::file_tab_requests::{FileTabView, bar_refusal, reach_file_tab, refusal_to_show_reached};
use super::json_reply;
use super::tab_descriptions::describe_tab;
use crate::files::BarRefusal;
use crate::find::HasFindBar;
use crate::workspace::{Workspace, workspace_window};

pub(super) fn find_in_file_tab(
    id: Uuid,
    action: &FindBarAction,
    cx: &mut App,
) -> Result<ControlReply, ControlRefusal> {
    find(id, action, cx).map(|description| json_reply(&description))
}

/// Closing needs no view on screen, so a bar left up over a tab since hidden
/// still goes.
fn find(id: Uuid, action: &FindBarAction, cx: &mut App) -> Result<Value, ControlRefusal> {
    let reached = reach_file_tab(id, cx)?;
    let handle = workspace_window(cx).ok_or(ControlRefusal::NoWindow {})?;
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
            describe_tab(id, Some(workspace), cx)
        })
        .map_err(|_| ControlRefusal::NoWindow {})?
}

/// Opening needs text; the rest need the bar up, and a step its text.
pub(super) fn refusal_to_find(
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

pub(super) fn act_on_find_bar<V: HasFindBar>(
    view: &mut V,
    action: &FindBarAction,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    match action {
        FindBarAction::Open { text } => view.show_find_text(text, window, cx),
        FindBarAction::Next {} => view.step_find(CycleDirection::Next, cx),
        FindBarAction::Previous {} => view.step_find(CycleDirection::Previous, cx),
        FindBarAction::Close {} => view.close_find_where_it_is(window, cx),
    }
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
            FileTabView::File(view) => view.read(cx).refusal_to_find(cx),
            FileTabView::AllChanges(view) => view.read(cx).refusal_to_find(),
        }
    }

    fn act(&self, action: &FindBarAction, window: &mut Window, cx: &mut Context<Workspace>) {
        match self {
            FileTabView::File(view) => {
                view.update(cx, |view, cx| act_on_find_bar(view, action, window, cx))
            }
            FileTabView::AllChanges(view) => {
                view.update(cx, |view, cx| act_on_find_bar(view, action, window, cx))
            }
        }
    }
}

#[cfg(test)]
mod tests {

    use gpui::WindowVisibility;
    use multishell_core::model::worktree::WorktreeId;

    use super::*;
    use crate::window_requests::tests::REPOSITORY;
    use crate::workspace::tests::{store_with_one_project, window_over};
    use crate::workspace_state::change;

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
    fn a_bar_left_on_a_tab_since_hidden_closes_though_no_step_is_taken_there() {
        let repository = &WorktreeId::new(REPOSITORY);
        let (_folder, mut store) = store_with_one_project();
        store.select_worktree(Some(repository));
        let id = store.open_file_tab("a.rs", repository).unwrap().id.uuid();
        let (mut cx, window) = window_over(store);
        cx.run_until_parked();
        window
            .update(&mut cx, |workspace, window, cx| {
                let reached = reach_file_tab(id, cx).unwrap();
                let view = reached.view(workspace, cx).unwrap();
                let open = FindBarAction::Open {
                    text: "one".to_owned(),
                };
                view.act(&open, window, cx);
            })
            .unwrap();
        cx.update(|cx| {
            change(cx, |store| {
                store.open_file_tab("b.rs", repository).map(|_| ())
            })
        });
        cx.run_until_parked();

        cx.update(|cx| {
            let step = find(id, &FindBarAction::Next {}, cx);
            assert_eq!(step, Err(ControlRefusal::TabNotShown { id }));
            assert!(find(id, &FindBarAction::Close {}, cx).is_ok());
            let again = find(id, &FindBarAction::Close {}, cx);
            assert_eq!(again, Err(ControlRefusal::NoFindBar { id }));
        });
    }

    #[test]
    fn a_find_with_no_text_is_refused_for_that_even_in_a_covered_window() {
        let repository = &WorktreeId::new(REPOSITORY);
        let (_folder, mut store) = store_with_one_project();
        store.select_worktree(Some(repository));
        let id = store.open_file_tab("a.rs", repository).unwrap().id.uuid();
        let (cx, window) = window_over(store);
        cx.simulate_window_visibility_change(window.into(), WindowVisibility::Hidden);
        cx.run_until_parked();
        let open = |text: &str| FindBarAction::Open {
            text: text.to_owned(),
        };

        let refusals = cx.update(|cx| [find(id, &open(""), cx), find(id, &open("one"), cx)]);

        let no_text = Err(ControlRefusal::NoFindText { id });
        assert_eq!(refusals, [no_text, Err(ControlRefusal::WindowCovered {})]);
    }
}
