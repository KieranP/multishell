//! The name field a tab's Rename opens in place of its title.

use gpui::{Context, Entity, Focusable, Subscription, Window, prelude::*};
use multishell_core::model::tabs::{TabId, TerminalTab};
use multishell_ui::appearance::Appearance;
use multishell_ui::components::tab_stepping::is_keyboard_free;
use multishell_ui::components::text_field::{
    TextField, TextFieldColors, TextFieldEvent, recolor_with_theme,
};
use multishell_ui::theme::{InterfaceSection, Theme};

use super::tab_area::TabArea;
use crate::words::t;
use crate::workspace_state::change;

/// A tab's title swapped for a text field.
pub(super) struct Rename {
    pub(super) tab: TabId,
    pub(super) field: Entity<TextField>,
    _heard: [Subscription; 2],
}

impl TabArea {
    /// The tab's title swaps for a field holding it.
    pub(super) fn begin_renaming(
        &mut self,
        tab: &TerminalTab,
        is_shown: bool,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) {
        let id = tab.id;
        let theme = cx.global::<Appearance>().theme;
        let section = if is_shown {
            InterfaceSection::TerminalTab
        } else {
            InterfaceSection::TabBar
        };
        let colors_in = move |theme: &Theme| TextFieldColors::of(theme, section);
        let title = self.tab_title(tab, cx);
        let field = cx.new(|cx| {
            TextField::new(colors_in(theme), window, cx)
                .with_text(&title)
                .with_placeholder(t!("tab-name-prompt").into())
                .commits_when_left()
        });
        let focus_handle = field.focus_handle(cx);
        window.focus(&focus_handle, cx);
        let events = cx.subscribe_in(&field, window, move |area, _, event, window, cx| {
            area.end_renaming(id, event, window, cx);
        });
        let theme_changes = recolor_with_theme(&field, colors_in, cx);
        self.rename = Some(Rename {
            tab: id,
            field,
            _heard: [events, theme_changes],
        });
        cx.notify();
    }

    /// From the command line, a keybind or the tab's menu: this tab's open name
    /// field goes, another tab's stays.
    pub(crate) fn rename_from_outside(
        &mut self,
        id: TabId,
        title: Option<&str>,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) {
        if let Some(rename) = self.rename.take_if(|rename| rename.tab == id) {
            self.take_keyboard_from_name_field(&rename, window, cx);
        }
        change(cx, |store| store.set_custom_title(id, title));
        cx.notify();
    }

    pub(crate) fn is_renaming_a_tab(&self) -> bool {
        self.rename.is_some()
    }

    /// The name field's Escape, where one is open.
    pub(crate) fn cancel_renaming(&mut self, window: &mut Window, cx: &mut Context<TabArea>) {
        if let Some(id) = self.rename.as_ref().map(|rename| rename.tab) {
            self.end_renaming(id, &TextFieldEvent::Cancel, window, cx);
        }
    }

    /// Ignored once the edit has ended, so the blur an Escape causes does not
    /// commit what the Escape threw away.
    fn end_renaming(
        &mut self,
        id: TabId,
        event: &TextFieldEvent,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) {
        if matches!(event, TextFieldEvent::Changed(_)) {
            return;
        }
        let Some(rename) = self.rename.take_if(|rename| rename.tab == id) else {
            return;
        };
        if let TextFieldEvent::Commit(name) = event {
            change(cx, |store| store.set_custom_title(id, Some(name)));
        }
        self.take_keyboard_from_name_field(&rename, window, cx);
        cx.notify();
    }

    /// A field left for another field or pane leaves the keyboard there. One
    /// whose window went behind another still holds it, for the pane to take.
    fn take_keyboard_from_name_field(
        &mut self,
        rename: &Rename,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) {
        if rename.field.focus_handle(cx).is_focused(window) || is_keyboard_free(window, cx) {
            self.hand_keyboard_to_active_pane(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::tests::{REPOSITORY, store_with_one_project, window_over};
    use crate::workspace_state::saved_workspace;
    use multishell_core::model::worktree::WorktreeId;

    #[test]
    fn a_rename_from_the_command_line_takes_down_its_own_tabs_name_field_and_not_anothers() {
        let (_folder, mut store) = store_with_one_project();
        let repository = &WorktreeId::new(REPOSITORY);
        let renamed = store.open_tab(repository, None, None).unwrap();
        let other = store.open_tab(repository, None, None).unwrap();
        store.select_worktree(Some(repository));
        let (mut cx, window) = window_over(store);
        cx.run_until_parked();
        let mut field_left_after_renaming = |edited: &TerminalTab, id: TabId, title: &str| {
            window
                .update(&mut cx, |workspace, window, cx| {
                    let area = workspace.tab_areas().next().unwrap().1.clone();
                    area.update(cx, |area, cx| {
                        area.begin_renaming(edited, true, window, cx);
                        area.rename_from_outside(id, Some(title), window, cx);
                        area.rename.as_ref().map(|rename| rename.tab)
                    })
                })
                .unwrap()
        };

        let after_its_own = field_left_after_renaming(&renamed, renamed.id, "Server");
        let after_anothers = field_left_after_renaming(&other, renamed.id, "Build");

        assert_eq!(after_its_own, None);
        assert_eq!(after_anothers, Some(other.id));
        let title = cx.update(|cx| {
            let saved = saved_workspace(cx).unwrap();
            saved.tab(renamed.id).unwrap().custom_title.clone()
        });
        assert_eq!(title.as_deref(), Some("Build"));
    }
}
