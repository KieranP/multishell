//! A worktree's tab strip over its shown tab, or the placeholder while it has
//! none; it owns the worktree's tabs and answers the tab commands.

use gpui::{
    Action, App, Context, Entity, FocusHandle, Focusable, IntoElement, Render, ScrollHandle,
    Subscription, Window, actions, div, prelude::*,
};

use super::worktree_tabs::{Direction, Tab, TabHome, TabId, TabPosition, WorktreeTabs};
use crate::app::Shortcut;
use crate::appearance::Appearance;
use crate::components::text_field::{TextField, TextFieldColors, TextFieldEvent};
use crate::theme::{InterfaceColorKey, InterfaceSection};
use crate::words::t;

actions!(tabs, [NewTab, CloseTab, ShowNextTab, ShowPreviousTab]);

pub(crate) const KEY_CONTEXT: &str = "TabArea";

/// Cmd+1 to Cmd+8 show that tab, Cmd+9 the last.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = tabs, no_json)]
struct ShowTab {
    position: TabPosition,
}

/// Close Pane and Close Tab are one key each in the Swift app; both close
/// the tab until a tab can hold two panes. Cmd+1 to Cmd+9 are new.
pub(crate) fn shortcuts() -> Vec<Shortcut> {
    let show = |position| Box::new(ShowTab { position });
    vec![
        ("secondary-t", Box::new(NewTab)),
        ("secondary-w", Box::new(CloseTab)),
        ("secondary-shift-w", Box::new(CloseTab)),
        ("ctrl-tab", Box::new(ShowNextTab)),
        ("ctrl-shift-tab", Box::new(ShowPreviousTab)),
        ("secondary-1", show(TabPosition::Number(1))),
        ("secondary-2", show(TabPosition::Number(2))),
        ("secondary-3", show(TabPosition::Number(3))),
        ("secondary-4", show(TabPosition::Number(4))),
        ("secondary-5", show(TabPosition::Number(5))),
        ("secondary-6", show(TabPosition::Number(6))),
        ("secondary-7", show(TabPosition::Number(7))),
        ("secondary-8", show(TabPosition::Number(8))),
        ("secondary-9", show(TabPosition::Last)),
    ]
}

pub(crate) struct TabArea {
    tabs: WorktreeTabs,
    focus_handle: FocusHandle,
    /// Set by the workspace, which lays out the columns, so the strip fits its
    /// tabs without measuring itself a frame late.
    width: f32,
    pub(super) strip_scroll: ScrollHandle,
    /// The shown tab the strip last scrolled into view.
    pub(super) revealed: Option<TabId>,
    pub(super) hovered: Option<TabId>,
    pub(super) rename: Option<Rename>,
    pub(super) drag: Option<TabDrag>,
}

/// A tab's title swapped for a text field.
pub(super) struct Rename {
    pub(super) tab: TabId,
    pub(super) field: Entity<TextField>,
    _events: Subscription,
}

/// A tab being dragged along the strip, and where it sat as the drag began.
pub(super) struct TabDrag {
    pub(super) tab: TabId,
    home: TabHome,
}

impl TabArea {
    /// Opens with one tab, as selecting a worktree opens a terminal by default.
    pub(crate) fn new(cx: &mut Context<TabArea>) -> TabArea {
        let mut tabs = WorktreeTabs::default();
        tabs.open_tab();
        TabArea {
            tabs,
            focus_handle: cx.focus_handle(),
            width: 0.0,
            strip_scroll: ScrollHandle::new(),
            revealed: None,
            hovered: None,
            rename: None,
            drag: None,
        }
    }

    pub(crate) fn set_width(&mut self, width: f32) {
        self.width = width;
    }

    pub(super) fn tabs(&self) -> &WorktreeTabs {
        &self.tabs
    }

    pub(super) fn width(&self) -> f32 {
        self.width
    }

    pub(super) fn open_tab(&mut self, window: &mut Window, cx: &mut Context<TabArea>) {
        self.tabs.open_tab();
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(super) fn close_tab(&mut self, id: TabId, cx: &mut Context<TabArea>) {
        if !self.tabs.close_tab(id) {
            return;
        }
        if self.rename.as_ref().is_some_and(|rename| rename.tab == id) {
            self.rename = None;
        }
        if self.hovered == Some(id) {
            self.hovered = None;
        }
        cx.notify();
    }

    pub(super) fn show_tab(&mut self, id: TabId, window: &mut Window, cx: &mut Context<TabArea>) {
        if self.tabs.show_tab(id) {
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    /// A double click on a tab: its title swaps for a field holding it.
    pub(super) fn begin_renaming(
        &mut self,
        id: TabId,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) {
        let Some(tab) = self.tabs.tab(id) else {
            return;
        };
        let theme = cx.global::<Appearance>().theme;
        let section = if self.tabs.shown() == Some(id) {
            InterfaceSection::TerminalTab
        } else {
            InterfaceSection::TabBar
        };
        let colors = TextFieldColors {
            text: theme.interface_color(InterfaceColorKey::Text, section),
            placeholder: theme.interface_color(InterfaceColorKey::TextTertiary, section),
            selection: theme.interface_color(InterfaceColorKey::SelectionBackground, section),
        };
        let title = shown_title(tab);
        let field = cx.new(|cx| {
            TextField::new(colors, window, cx)
                .with_text(&title)
                .with_placeholder(t!("tab-name-prompt").into())
                .commits_when_left()
        });
        let focus_handle = field.focus_handle(cx);
        window.focus(&focus_handle, cx);
        let events = cx.subscribe_in(&field, window, move |area, _, event, window, cx| {
            area.end_renaming(id, event, window, cx);
        });
        self.rename = Some(Rename {
            tab: id,
            field,
            _events: events,
        });
        cx.notify();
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
        if matches!(event, TextFieldEvent::Changed(_))
            || self.rename.as_ref().map(|rename| rename.tab) != Some(id)
        {
            return;
        }
        self.rename = None;
        if let TextFieldEvent::Commit(name) = event {
            self.tabs.set_custom_title(id, name);
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// The pointer passing over `anchor` while `id` is dragged: the dragged tab
    /// moves there at once, so the strip shows where it would land.
    pub(super) fn shuffle(
        &mut self,
        id: TabId,
        placement: super::worktree_tabs::Placement,
        anchor: TabId,
        cx: &mut Context<TabArea>,
    ) {
        if self.drag.is_none()
            && let Some(home) = self.tabs.home_of(id)
        {
            self.drag = Some(TabDrag { tab: id, home });
        }
        if self.tabs.move_tab(id, placement, anchor) {
            cx.notify();
        }
    }

    /// A drop on the strip keeps where the shuffle left the tab.
    pub(super) fn end_drag(&mut self, cx: &mut Context<TabArea>) {
        self.drag = None;
        cx.notify();
    }

    /// A drag that ended anywhere but the strip puts its tab back.
    fn settle_abandoned_drag(&mut self, cx: &App) {
        if cx.has_active_drag() {
            return;
        }
        if let Some(drag) = self.drag.take() {
            self.tabs.put_back(drag.tab, &drag.home);
        }
    }

    fn change_shown_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<TabArea>,
        change: impl FnOnce(&mut WorktreeTabs) -> bool,
    ) {
        if change(&mut self.tabs) {
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }
}

/// The user's name, else the shell's title, which comes with terminals.
pub(super) fn shown_title(tab: &Tab) -> String {
    tab.custom_title()
        .map(str::to_owned)
        .unwrap_or_else(|| t!("tab-shell"))
}

impl Focusable for TabArea {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TabArea {
    fn render(&mut self, _: &mut Window, cx: &mut Context<TabArea>) -> impl IntoElement {
        self.settle_abandoned_drag(cx);
        let theme = cx.global::<Appearance>().theme;
        let body = if self.tabs.shown().is_some() {
            div()
                .flex_1()
                .bg(theme.terminal_background())
                .into_any_element()
        } else {
            super::no_tabs_placeholder::render(cx).into_any_element()
        };
        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|area, _: &NewTab, window, cx| area.open_tab(window, cx)))
            .on_action(cx.listener(|area, _: &CloseTab, _, cx| {
                if let Some(shown) = area.tabs.shown() {
                    area.close_tab(shown, cx);
                }
            }))
            .on_action(cx.listener(|area, action: &ShowTab, window, cx| {
                area.change_shown_tab(window, cx, |tabs| tabs.show_tab_at(action.position));
            }))
            .on_action(cx.listener(|area, _: &ShowNextTab, window, cx| {
                area.change_shown_tab(window, cx, |tabs| tabs.show_neighbour(Direction::Next));
            }))
            .on_action(cx.listener(|area, _: &ShowPreviousTab, window, cx| {
                area.change_shown_tab(window, cx, |tabs| tabs.show_neighbour(Direction::Previous));
            }))
            .flex()
            .flex_col()
            .size_full()
            .when(self.tabs.shown().is_some(), |area| {
                area.child(self.strip(cx))
            })
            .child(body)
    }
}
