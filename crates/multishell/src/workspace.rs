use gpui::{
    Context, CursorStyle, DragMoveEvent, Entity, Focusable, MouseButton, MouseDownEvent, Window,
    div, prelude::*, px,
};

use crate::appearance::Appearance;
use crate::metrics::{HAIRLINE_THICKNESS, HEADER_HEIGHT};
use crate::sidebar::{INITIAL_SIDEBAR_WIDTH, Sidebar, dragged_sidebar_width, sidebar_width_range};
use crate::tabs::TabArea;
use crate::theme::{InterfaceColorKey, InterfaceSection};

/// How wide the sidebar's edge answers the pointer, wider than its hairline.
const RESIZE_GRAB_WIDTH: f32 = 8.0;

/// The window's root: the sidebar, its draggable edge, and the worktree's
/// header over its tab area.
pub(crate) struct Workspace {
    sidebar: Entity<Sidebar>,
    tab_area: Entity<TabArea>,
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
    /// Hands the keyboard to the tab area, where the tab commands are answered.
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Workspace {
        let tab_area = cx.new(|cx| TabArea::new(window, cx));
        window.focus(&tab_area.focus_handle(cx), cx);
        Workspace {
            sidebar: cx.new(|_| Sidebar::new()),
            tab_area,
            sidebar_width: INITIAL_SIDEBAR_WIDTH,
            sidebar_drag: None,
        }
    }

    pub(crate) fn tab_area(&self) -> &Entity<TabArea> {
        &self.tab_area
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
        self.tab_area
            .update(cx, |area, _| area.set_width(detail_width));
        self.sidebar
            .update(cx, |sidebar, _| sidebar.set_width(sidebar_width));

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
                .child(div().flex_1().min_h_0().child(self.tab_area.clone()));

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
    }
}
