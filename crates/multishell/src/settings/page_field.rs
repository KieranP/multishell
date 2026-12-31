//! A page's text field beside what the store holds for it, so that a value
//! changed elsewhere shows and one not yet saved is kept.

use gpui::{App, Entity, SharedString, Subscription, prelude::*};
use multishell_ui::components::text_field::{TextField, TextFieldEvent};

use super::page_controls::{FieldCommit, FieldWrite};
use super::window::SettingsView;

pub(super) struct PageField {
    pub(super) field: Entity<TextField>,
    /// As last read, which can differ from what was typed: a list of paths
    /// drops its blank lines.
    stored: String,
    /// `None` for a field written as it is typed in.
    commit: Option<FieldCommit>,
    _subscription: Subscription,
}

impl PageField {
    pub(super) fn written_as_typed(
        id: SharedString,
        field: Entity<TextField>,
        stored: String,
        read: impl Fn(&App) -> String + 'static,
        write: FieldWrite,
        cx: &mut Context<SettingsView>,
    ) -> PageField {
        let subscription = cx.subscribe(&field, move |view, _, event: &TextFieldEvent, cx| {
            let TextFieldEvent::Changed(text) = event else {
                return;
            };
            if view.page_field(&id).is_some_and(|it| it.stored == *text) {
                return;
            }
            write(text, cx);
            let stored = read(cx);
            if let Some(field) = view.page_field(&id) {
                field.stored = stored;
            }
        });
        PageField {
            field,
            stored,
            commit: None,
            _subscription: subscription,
        }
    }

    /// Written on Return or on leaving it.
    pub(super) fn committed(
        id: SharedString,
        field: Entity<TextField>,
        stored: String,
        commit: FieldCommit,
        cx: &mut Context<SettingsView>,
    ) -> PageField {
        let subscription = cx.subscribe(&field, {
            let commit = commit.clone();
            move |view, entity, event: &TextFieldEvent, cx| {
                let TextFieldEvent::Commit(text) = event else {
                    return;
                };
                let shown = commit(text, cx);
                entity.update(cx, |field, cx| field.set_text(&shown, cx));
                if let Some(field) = view.page_field(&id) {
                    field.stored = shown;
                }
            }
        });
        PageField {
            field,
            stored,
            commit: Some(commit),
            _subscription: subscription,
        }
    }

    /// Text not yet saved stays, as does a phrase an input method is composing.
    pub(super) fn follow(&mut self, stored: String, cx: &mut App) {
        if stored == self.stored
            || self.unsaved_text(cx).is_some()
            || self.field.read(cx).is_composing()
        {
            return;
        }
        self.stored = stored;
        self.field
            .update(cx, |field, cx| field.set_text(&self.stored, cx));
    }

    /// For a field going with its page or window, which no blur tells.
    pub(super) fn save_unsaved(&self, cx: &mut App) {
        if let Some(commit) = &self.commit
            && let Some(text) = self.unsaved_text(cx)
        {
            commit(&text, cx);
        }
    }

    fn unsaved_text(&self, cx: &App) -> Option<String> {
        let text = self.field.read(cx).text();
        (self.commit.is_some() && text != self.stored).then(|| text.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Focusable, TestAppContext, VisualTestContext};
    use tempfile::TempDir;

    use super::*;
    use crate::settings::location::{SettingsLocation, SettingsSection};
    use crate::settings::test_support::{open, project_page, set_up};
    use crate::window_requests::write_global_setting;
    use crate::workspace_state::{empty_store_for_test, saved_workspace};

    const PORT_START: &str = "worktrees-port-block-start";
    const HOOK_TIMEOUT: &str = "worktrees-hook-timeout";

    fn new_worktrees_page(
        cx: &mut TestAppContext,
    ) -> (TempDir, Entity<SettingsView>, &mut VisualTestContext) {
        let (folder, store) = empty_store_for_test();
        set_up(store, cx);
        cx.update(|cx| {
            crate::key_bindings::bind_text_field_for_test(cx);
        });
        let location = SettingsLocation::all_projects(SettingsSection::WorktreesNew);
        let (view, cx) = open(cx, location);
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        (folder, view, cx)
    }

    fn type_over(id: &str, text: &str, view: &Entity<SettingsView>, cx: &mut VisualTestContext) {
        let field = view.read_with(cx, |view, _| view.fields[id].field.clone());
        cx.update(|window, cx| window.focus(&field.focus_handle(cx), cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("secondary-a");
        cx.simulate_input(text);
        cx.run_until_parked();
    }

    fn shown_in(id: &str, view: &Entity<SettingsView>, cx: &mut VisualTestContext) -> String {
        view.read_with(cx, |view, cx| {
            view.fields[id].field.read(cx).text().to_owned()
        })
    }

    fn saved_port_start(cx: &mut VisualTestContext) -> i64 {
        cx.update(|_, cx| saved_workspace(cx).unwrap().port_block_start)
    }

    #[test]
    fn a_number_is_saved_on_return_within_its_limits_and_shown_as_saved() {
        let mut cx = TestAppContext::single();
        let (_folder, view, cx) = new_worktrees_page(&mut cx);
        let before = saved_port_start(cx);

        type_over(PORT_START, "70000", &view, cx);
        assert_eq!(saved_port_start(cx), before);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();

        assert_eq!(saved_port_start(cx), 65535);
        assert_eq!(shown_in(PORT_START, &view, cx), "65535");
    }

    #[test]
    fn a_number_is_saved_on_leaving_its_field_and_text_that_is_none_goes_back() {
        let mut cx = TestAppContext::single();
        let (_folder, view, cx) = new_worktrees_page(&mut cx);

        type_over(HOOK_TIMEOUT, "-5", &view, cx);
        type_over(PORT_START, "soon", &view, cx);
        assert_eq!(shown_in(HOOK_TIMEOUT, &view, cx), "0");
        type_over(HOOK_TIMEOUT, "90", &view, cx);

        let saved = saved_port_start(cx).to_string();
        assert_eq!(shown_in(PORT_START, &view, cx), saved);
    }

    #[test]
    fn a_field_follows_a_value_set_elsewhere_and_the_next_key_adds_to_it() {
        let mut cx = TestAppContext::single();
        let (_folder, view, cx) = new_worktrees_page(&mut cx);
        type_over("worktrees-branch-prefix", "kp/", &view, cx);

        cx.update(|_, cx| {
            for (key, value) in [
                ("worktreeDefaults.branchPrefix", "team/"),
                ("portBlockStart", "4100"),
            ] {
                write_global_setting(key, value, cx).unwrap();
            }
        });
        cx.run_until_parked();
        assert_eq!(shown_in("worktrees-branch-prefix", &view, cx), "team/");
        assert_eq!(shown_in(PORT_START, &view, cx), "4100");

        cx.simulate_input("x");
        cx.run_until_parked();
        let saved = cx.update(|_, cx| saved_workspace(cx).unwrap().worktree_defaults.clone());
        assert_eq!(saved.branch_prefix, "team/x");
    }

    #[test]
    fn a_number_being_typed_is_kept_when_another_is_set_elsewhere() {
        let mut cx = TestAppContext::single();
        let (_folder, view, cx) = new_worktrees_page(&mut cx);
        type_over(PORT_START, "40", &view, cx);

        cx.update(|_, cx| write_global_setting("portBlockStart", "4100", cx))
            .unwrap();
        cx.run_until_parked();
        assert_eq!(shown_in(PORT_START, &view, cx), "40");

        cx.simulate_input("00");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(saved_port_start(cx), 4000);
    }

    #[test]
    fn a_list_field_keeps_the_new_line_typed_though_the_store_drops_it() {
        let (_folder, mut cx, location) = project_page(SettingsSection::Worktrees, |_, _| {});
        let scope = location.scope;
        let location = SettingsLocation {
            scope,
            section: SettingsSection::HooksCreate,
        };
        let (view, cx) = open(&mut cx, location);
        let id = "hooks-linked-paths";
        let field = view.read_with(cx, |view, _| view.fields[id].field.clone());

        field.update(cx, |field, cx| field.set_text(".env\n", cx));
        cx.run_until_parked();

        assert_eq!(shown_in(id, &view, cx), ".env\n");
    }

    #[test]
    fn a_number_still_being_typed_is_saved_as_its_page_or_window_goes() {
        let mut cx = TestAppContext::single();
        let (_folder, view, cx) = new_worktrees_page(&mut cx);

        type_over(PORT_START, "4000", &view, cx);
        view.update(cx, |view, cx| view.show(SettingsLocation::START, cx));
        cx.run_until_parked();
        assert_eq!(saved_port_start(cx), 4000);

        let location = SettingsLocation::all_projects(SettingsSection::WorktreesNew);
        view.update(cx, |view, cx| view.show(location, cx));
        cx.run_until_parked();
        type_over(PORT_START, "5000", &view, cx);
        drop(view);
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
        assert_eq!(
            cx.cx
                .update(|cx| saved_workspace(cx).unwrap().port_block_start),
            5000
        );
    }
}
