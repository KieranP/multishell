use std::collections::HashMap;

use gpui::{
    AnyElement, AnyView, App, Context, CursorStyle, DragMoveEvent, Entity, Focusable, MouseButton,
    MouseDownEvent, Subscription, Window, div, hsla, prelude::*, px,
};
use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::SessionState;
use uuid::Uuid;

use crate::appearance::Appearance;
use crate::metrics::{HAIRLINE_THICKNESS, HEADER_HEIGHT};
use crate::projects::{RemoteProjectSheet, RemoteProjectSheetEvent};
use crate::sidebar::{
    INITIAL_SIDEBAR_WIDTH, Sidebar, SidebarEvent, dragged_sidebar_width, sidebar_width_range,
};
use crate::tabs::TabArea;
use crate::theme::{InterfaceColorKey, InterfaceSection};
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::{
    self, NewWorktreeSheet, NewWorktreeSheetEvent, WorktreeTabs, show_creation, shown_creation,
    stage_of, stage_view,
};

/// How wide the sidebar's edge answers the pointer, wider than its hairline.
const RESIZE_GRAB_WIDTH: f32 = 8.0;

/// Dims the window behind a sheet.
const SHEET_BACKDROP_OPACITY: f32 = 0.3;
const SHEET_TOP_GAP: f32 = 80.0;

/// The window's root: the sidebar, its draggable edge, and the selected
/// worktree's header over its tab area.
pub(crate) struct Workspace {
    sidebar: Entity<Sidebar>,
    /// Each worktree's tabs, made when it is first selected or asked for and
    /// dropped, closing its shells, when it leaves the store.
    tab_areas: HashMap<WorktreeId, Entity<TabArea>>,
    /// The worktree whose area last took the keyboard.
    focused_worktree: Option<WorktreeId>,
    sheet: Option<(AnyView, Subscription)>,
    _sidebar_events: Subscription,
    /// Not clamped: a window narrowed and widened again gets it back.
    sidebar_width: f32,
    sidebar_drag: Option<SidebarDrag>,
}

/// Where the sidebar's edge was taken hold of.
struct SidebarDrag {
    start_width: f32,
    start_x: f32,
}

/// What dragging the sidebar's edge carries.
#[derive(Clone, Copy)]
struct SidebarResize;

/// Nothing follows the pointer: the edge itself moves.
struct ResizePreview;

impl Render for ResizePreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<ResizePreview>) -> impl IntoElement {
        div()
    }
}

impl Workspace {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Workspace {
        let sidebar = cx.new(|_| Sidebar::new());
        let sidebar_events = cx.subscribe_in(
            &sidebar,
            window,
            |workspace, _, event, window, cx| match event {
                SidebarEvent::NewWorktree(project) => {
                    workspace.open_new_worktree_sheet(project.clone(), window, cx);
                }
                SidebarEvent::NewRemoteProject => {
                    workspace.open_remote_project_sheet(window, cx);
                }
                SidebarEvent::ShowTab(tab) => {
                    workspace.show_tab(*tab, window, cx);
                }
            },
        );
        Workspace {
            sidebar,
            tab_areas: HashMap::new(),
            focused_worktree: None,
            sheet: None,
            _sidebar_events: sidebar_events,
            sidebar_width: INITIAL_SIDEBAR_WIDTH,
            sidebar_drag: None,
        }
    }

    pub(crate) fn tab_areas(&self) -> impl Iterator<Item = (&WorktreeId, &Entity<TabArea>)> {
        self.tab_areas.iter()
    }

    /// The worktree's area, made with no tab where it has none yet; `None`
    /// for a worktree not in the store.
    pub(crate) fn tab_area_of(
        &mut self,
        worktree: &WorktreeId,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Option<Entity<TabArea>> {
        if let Some(area) = self.tab_areas.get(worktree) {
            return Some(area.clone());
        }
        let home = {
            let workspace = saved_workspace(cx)?;
            worktrees::shell_home(workspace, workspace.worktree(worktree)?)
        };
        let area = cx.new(|cx| TabArea::new(home, false, window, cx));
        cx.observe(&area, |_, _, cx| cx.notify()).detach();
        self.tab_areas.insert(worktree.clone(), area.clone());
        Some(area)
    }

    /// Selects the worktree holding the tab too; `false` where none holds it.
    pub(crate) fn show_tab(
        &mut self,
        tab: Uuid,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> bool {
        for (worktree, area) in &self.tab_areas {
            if area.update(cx, |area, cx| area.show_tab_with_id(tab, window, cx)) {
                let worktree = worktree.clone();
                show_creation(None, cx);
                change(cx, |store| store.select_worktree(Some(&worktree)));
                self.focused_worktree = None;
                return true;
            }
        }
        false
    }

    /// What `worktrees list` and the sidebar read of each worktree's tabs.
    pub(crate) fn worktree_tabs(&self, cx: &App) -> HashMap<WorktreeId, WorktreeTabs> {
        let selected = saved_workspace(cx).and_then(|it| it.selected_worktree_id.clone());
        self.tab_areas
            .iter()
            .map(|(id, area)| {
                let rows = area.read(cx).pane_rows(cx);
                let tabs = WorktreeTabs {
                    count: rows.len(),
                    state: SessionState::most_urgent(rows.iter().filter_map(|row| row.state)),
                    is_in_view: selected.as_ref() == Some(id),
                };
                (id.clone(), tabs)
            })
            .collect()
    }

    fn open_new_worktree_sheet(
        &mut self,
        project: ProjectId,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let sheet = cx.new(|cx| NewWorktreeSheet::new(project, window, cx));
        let events = cx.subscribe_in(&sheet, window, |workspace, _, event, window, cx| {
            let NewWorktreeSheetEvent::Closed = event;
            workspace.close_sheet(window, cx);
        });
        self.sheet = Some((sheet.into(), events));
        cx.notify();
    }

    fn open_remote_project_sheet(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        let sheet = cx.new(|cx| RemoteProjectSheet::new(window, cx));
        let events = cx.subscribe_in(&sheet, window, |workspace, _, event, window, cx| {
            let RemoteProjectSheetEvent::Closed = event;
            workspace.close_sheet(window, cx);
        });
        self.sheet = Some((sheet.into(), events));
        cx.notify();
    }

    fn close_sheet(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        self.sheet = None;
        self.focused_worktree = None;
        self.focus_selected(window, cx);
        cx.notify();
    }

    /// Makes the selected worktree's area as selecting it would, its first
    /// tab opened where the settings say, and drops those of worktrees gone.
    fn settle_tab_areas(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        let Some(workspace) = saved_workspace(cx) else {
            return;
        };
        self.tab_areas
            .retain(|id, _| workspace.worktree(id).is_some());
        let Some(selected) = workspace.selected_worktree() else {
            return;
        };
        let id = selected.id().clone();
        if self.tab_areas.contains_key(&id) || stage_of(&id, cx).is_some() {
            return;
        }
        let opens_first_tab = workspace
            .project(&selected.project_id)
            .and_then(|project| project.settings.opens_terminal_on_select)
            .unwrap_or(workspace.opens_terminal_on_select);
        let home = worktrees::shell_home(workspace, selected);
        let area = cx.new(|cx| TabArea::new(home, opens_first_tab, window, cx));
        cx.observe(&area, |_, _, cx| cx.notify()).detach();
        self.tab_areas.insert(id, area);
    }

    fn focus_selected(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        if self.sheet.is_some() {
            return;
        }
        let selected = saved_workspace(cx).and_then(|it| it.selected_worktree_id.clone());
        if selected == self.focused_worktree {
            return;
        }
        if let Some(area) = selected.as_ref().and_then(|id| self.tab_areas.get(id)) {
            window.focus(&area.focus_handle(cx), cx);
            self.focused_worktree = selected;
        }
    }

    /// A stage under way or failed stands in for the tabs until it ends.
    fn detail_body(&self, cx: &Context<Workspace>) -> Option<AnyElement> {
        let theme = cx.global::<Appearance>().theme;
        if let Some(folder) = shown_creation(cx)
            && let Some(stage) = stage_of(folder, cx)
        {
            return Some(stage_view(folder, stage, theme));
        }
        let selected = saved_workspace(cx)?.selected_worktree_id.as_ref()?;
        if let Some(stage) = stage_of(selected, cx) {
            return Some(stage_view(selected, stage, theme));
        }
        Some(self.tab_areas.get(selected)?.clone().into_any_element())
    }

    fn take_hold_of_edge(&mut self, event: &MouseDownEvent, sidebar_width: f32) {
        self.sidebar_drag = Some(SidebarDrag {
            start_width: sidebar_width,
            start_x: f32::from(event.position.x),
        });
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let appearance = cx.global::<Appearance>();
        let theme = appearance.theme;
        let ui_font_family = appearance.ui_font_family.clone();
        let window_width = f32::from(window.viewport_size().width);
        let range = sidebar_width_range(window_width);
        let sidebar_width = self.sidebar_width.clamp(*range.start(), *range.end());
        let detail_width = window_width - sidebar_width - HAIRLINE_THICKNESS;
        self.settle_tab_areas(window, cx);
        self.focus_selected(window, cx);
        for area in self.tab_areas.values() {
            area.update(cx, |area, _| area.set_width(detail_width));
        }
        let worktree_tabs = self.worktree_tabs(cx);
        let selected_rows = saved_workspace(cx)
            .and_then(|it| it.selected_worktree_id.as_ref())
            .and_then(|id| self.tab_areas.get(id))
            .map(|area| area.read(cx).pane_rows(cx))
            .unwrap_or_default();
        self.sidebar.update(cx, |sidebar, _| {
            sidebar.set_width(sidebar_width);
            sidebar.set_worktree_tabs(worktree_tabs, selected_rows);
        });
        let body = self.detail_body(cx);
        let sheet = self.sheet.as_ref().map(|(sheet, _)| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(SHEET_TOP_GAP))
                .bg(hsla(0.0, 0.0, 0.0, SHEET_BACKDROP_OPACITY))
                .occlude()
                .child(sheet.clone())
        });

        let edge = div()
            .flex_none()
            .w(px(HAIRLINE_THICKNESS))
            .h_full()
            .bg(theme.interface_color(InterfaceColorKey::Border, InterfaceSection::ProjectsPanel));
        // Drawn last, over the tab area, whose tabs would otherwise take half of it.
        let grab = div()
            .id("sidebar-edge")
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(
                sidebar_width + (HAIRLINE_THICKNESS - RESIZE_GRAB_WIDTH) / 2.0
            ))
            .w(px(RESIZE_GRAB_WIDTH))
            .cursor(CursorStyle::ResizeLeftRight)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |workspace, event: &MouseDownEvent, _, _| {
                    workspace.take_hold_of_edge(event, sidebar_width);
                }),
            )
            .on_drag(SidebarResize, |_, _, _, cx| cx.new(|_| ResizePreview));
        let detail =
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .h_full()
                .bg(theme.interface_color(InterfaceColorKey::Background, InterfaceSection::Detail))
                .child(div().flex_none().h(px(HEADER_HEIGHT)).bg(
                    theme.interface_color(InterfaceColorKey::Background, InterfaceSection::Header),
                ))
                .child(div().flex_1().min_h_0().children(body));

        div()
            .relative()
            .flex()
            .flex_row()
            .size_full()
            .font_family(ui_font_family)
            .on_drag_move(cx.listener(
                move |workspace, event: &DragMoveEvent<SidebarResize>, _, cx| {
                    let Some(drag) = &workspace.sidebar_drag else {
                        return;
                    };
                    let translation = f32::from(event.event.position.x) - drag.start_x;
                    workspace.sidebar_width =
                        dragged_sidebar_width(drag.start_width, translation, range.clone());
                    cx.notify();
                },
            ))
            .child(self.sidebar.clone())
            .child(edge)
            .child(detail)
            .child(grab)
            .children(sheet)
    }
}
