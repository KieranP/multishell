//! A worktree's tab strip over its shown tab, or the placeholder while it has
//! none; it owns the worktree's tabs and answers the tab commands.

use std::collections::HashMap;

use gpui::{
    Action, App, Context, Entity, FocusHandle, Focusable, IntoElement, OperatingSystem, Render,
    ScrollHandle, Subscription, Window, actions, div, prelude::*,
};

use gpui::{Bounds, Pixels};
use multishell_daemon::{SessionState, SessionSummary};
use uuid::Uuid;

use super::tab_title::{TitlePlace, shown_title};
use super::worktree_tabs::{Direction, Tab, TabHome, TabId, TabPosition, WorktreeTabs};
use crate::app::{Shortcut, window_keys};
use crate::appearance::Appearance;
use crate::components::text_field::{TextField, TextFieldColors, TextFieldEvent};
use crate::terminal::{self, ShellHome, TerminalPane, TerminalPaneEvent};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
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
pub(crate) fn shortcuts(os: OperatingSystem) -> Vec<Shortcut> {
    let show = |position| Box::new(ShowTab { position });
    vec![
        (window_keys(os, "cmd-t", "ctrl-shift-t"), Box::new(NewTab)),
        (window_keys(os, "cmd-w", "ctrl-shift-w"), Box::new(CloseTab)),
        (
            window_keys(os, "cmd-shift-w", "ctrl-alt-w"),
            Box::new(CloseTab),
        ),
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
    home: ShellHome,
    tabs: WorktreeTabs,
    panes: HashMap<TabId, OpenPane>,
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

/// A tab's terminal; dropping it closes the session.
struct OpenPane {
    /// What the helper names the tab by.
    tab: Uuid,
    pane: Entity<TerminalPane>,
    _events: Subscription,
}

/// One tab as the sidebar's pane rows show it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PaneRow {
    /// What the helper names the tab by.
    pub(crate) tab: Uuid,
    pub(crate) title: String,
    pub(crate) state: Option<SessionState>,
    pub(crate) is_shown: bool,
}

/// Where a pane the helper names is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PanePlace {
    Nowhere,
    /// In a tab that is not shown, so nothing draws it.
    OffScreen,
    /// Shown, at these bounds in the window, once it has drawn.
    Shown(Option<Bounds<Pixels>>),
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
    /// With one tab where `opens_first_tab`, as selecting a worktree opens a
    /// terminal by default.
    pub(crate) fn new(
        home: ShellHome,
        opens_first_tab: bool,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) -> TabArea {
        let mut tabs = WorktreeTabs::default();
        let mut panes = HashMap::new();
        if opens_first_tab {
            let first = tabs.open_tab();
            panes.insert(first, open_pane(first, &home, None, window, cx));
        }
        TabArea {
            home,
            tabs,
            panes,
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

    /// What the tab's shell last said of itself; nothing before it has started.
    pub(super) fn summary<'a>(&'a self, id: TabId, cx: &'a App) -> Option<&'a SessionSummary> {
        Some(self.panes.get(&id)?.pane.read(cx).summary())
    }

    pub(super) fn shown_title(&self, tab: &Tab, cx: &App) -> String {
        let summary = self.summary(tab.id(), cx);
        let worktree = self.home.directory.to_string_lossy();
        let home = terminal::home_directory();
        let home = home.to_string_lossy();
        shown_title(
            tab,
            summary.and_then(|summary| summary.title.as_deref()),
            summary.and_then(|summary| summary.directory.as_deref()),
            Some(TitlePlace {
                worktree: &worktree,
                home: &home,
            }),
        )
    }

    /// Each tab in strip order, as the sidebar lists them under the worktree.
    pub(crate) fn pane_rows(&self, cx: &App) -> Vec<PaneRow> {
        self.tabs
            .tabs()
            .iter()
            .filter_map(|tab| {
                Some(PaneRow {
                    tab: self.panes.get(&tab.id())?.tab,
                    title: self.shown_title(tab, cx),
                    state: self.summary(tab.id(), cx).and_then(|summary| summary.state),
                    is_shown: self.tabs.shown() == Some(tab.id()),
                })
            })
            .collect()
    }

    /// A click on the tab's state dot.
    pub(super) fn clear_state(&self, id: TabId, cx: &App) {
        if let Some(open) = self.panes.get(&id) {
            open.pane.read(cx).clear_state(cx);
        }
    }

    pub(super) fn open_tab(&mut self, window: &mut Window, cx: &mut Context<TabArea>) {
        self.open_tab_running(None, window, cx);
    }

    /// Shown, as a new tab is; returns the ids the helper names it and its pane by.
    pub(crate) fn open_tab_running(
        &mut self,
        command: Option<Vec<String>>,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) -> (Uuid, Uuid) {
        let id = self.tabs.open_tab();
        let open = open_pane(id, &self.home, command, window, cx);
        let ids = (open.tab, open.pane.read(cx).id());
        self.panes.insert(id, open);
        self.focus_shown(window, cx);
        cx.notify();
        ids
    }

    /// `false` where no tab has that id.
    pub(crate) fn show_tab_with_id(
        &mut self,
        tab: Uuid,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) -> bool {
        let found = self.panes.iter().find(|(_, open)| open.tab == tab);
        let Some((&id, _)) = found else {
            return false;
        };
        self.show_tab(id, window, cx);
        true
    }

    pub(crate) fn place_of_pane(&self, pane: Uuid, cx: &App) -> PanePlace {
        let found = self
            .panes
            .iter()
            .find(|(_, open)| open.pane.read(cx).id() == pane);
        match found {
            None => PanePlace::Nowhere,
            Some((&id, open)) if self.tabs.shown() == Some(id) => {
                PanePlace::Shown(open.pane.read(cx).drawn_bounds())
            }
            Some(_) => PanePlace::OffScreen,
        }
    }

    pub(crate) fn set_theme(&self, theme: &Theme, cx: &mut Context<TabArea>) {
        for open in self.panes.values() {
            open.pane.update(cx, |pane, cx| pane.set_theme(theme, cx));
        }
        cx.notify();
    }

    /// The shown tab's terminal takes the keys, else the area itself.
    fn focus_shown(&self, window: &mut Window, cx: &mut Context<TabArea>) {
        let focus_handle = self.focus_handle(cx);
        window.focus(&focus_handle, cx);
    }

    pub(super) fn close_tab(&mut self, id: TabId, window: &mut Window, cx: &mut Context<TabArea>) {
        let was_shown = self.tabs.shown() == Some(id);
        if !self.tabs.close_tab(id) {
            return;
        }
        self.panes.remove(&id);
        if was_shown {
            self.focus_shown(window, cx);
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
            self.focus_shown(window, cx);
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
        let title = self.shown_title(tab, cx);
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
        self.focus_shown(window, cx);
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
            self.focus_shown(window, cx);
            cx.notify();
        }
    }
}

fn open_pane(
    id: TabId,
    home: &ShellHome,
    command: Option<Vec<String>>,
    window: &mut Window,
    cx: &mut Context<TabArea>,
) -> OpenPane {
    let pane = cx.new(|cx| TerminalPane::new(Uuid::new_v4(), home.clone(), command, window, cx));
    let events = cx.subscribe_in(
        &pane,
        window,
        move |area, _, event, window, cx| match event {
            TerminalPaneEvent::Exited => area.close_tab(id, window, cx),
            TerminalPaneEvent::Changed => cx.notify(),
        },
    );
    OpenPane {
        tab: Uuid::new_v4(),
        pane,
        _events: events,
    }
}

impl Focusable for TabArea {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.tabs
            .shown()
            .and_then(|shown| self.panes.get(&shown))
            .map_or_else(
                || self.focus_handle.clone(),
                |open| open.pane.focus_handle(cx),
            )
    }
}

impl Render for TabArea {
    fn render(&mut self, _: &mut Window, cx: &mut Context<TabArea>) -> impl IntoElement {
        self.settle_abandoned_drag(cx);
        let theme = cx.global::<Appearance>().theme;
        let shown_pane = self.tabs.shown().and_then(|shown| self.panes.get(&shown));
        let body = if let Some(open) = shown_pane {
            div()
                .flex_1()
                .min_h_0()
                .bg(theme.terminal_background())
                .child(open.pane.clone())
                .into_any_element()
        } else {
            super::no_tabs_placeholder::render(cx).into_any_element()
        };
        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|area, _: &NewTab, window, cx| area.open_tab(window, cx)))
            .on_action(cx.listener(|area, _: &CloseTab, window, cx| {
                if let Some(shown) = area.tabs.shown() {
                    area.close_tab(shown, window, cx);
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
