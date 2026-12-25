//! The sidebar's and the Files panel's edges: dragged, fitted by a double
//! click, and set from the CLI, each width saved as it settles.

use std::ops::RangeInclusive;

use gpui::{
    App, ClickEvent, Context, CursorStyle, Div, MouseButton, MouseDownEvent, Pixels, Point,
    Stateful, Window, div, point, prelude::*, px,
};
use multishell_ui::components::empty_drag_preview::EmptyDragPreview;
use multishell_ui::components::title_bar::TitleBarElement;
use multishell_ui::metrics::HAIRLINE_THICKNESS;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::{Workspace, is_files_panel_on_screen};
use crate::panel_widths::{PanelEdge, dragged_width, fitted_width, save_width};
use crate::side_columns::SideColumnWidths;

/// How wide a panel's edge answers the pointer, wider than its hairline.
const RESIZE_GRAB_WIDTH: f32 = 8.0;

/// Where a panel's edge was taken hold of.
pub(super) struct EdgeDrag {
    edge: PanelEdge,
    start_width: f32,
    start_x: f32,
    has_moved: bool,
}

/// What dragging a panel's edge carries.
#[derive(Clone, Copy)]
pub(super) struct ResizedEdge(pub(super) PanelEdge);

pub(super) fn edge_line(section: InterfaceSection, theme: &Theme) -> Div {
    div()
        .flex_none()
        .w(px(HAIRLINE_THICKNESS))
        .h_full()
        .bg(theme.interface_color(InterfaceColorKey::Border, section))
}

/// The strip over a panel's line, `x` from the window's left, that takes the pointer.
pub(super) fn panel_edge(
    edge: PanelEdge,
    x: f32,
    columns: SideColumnWidths,
    cx: &Context<Workspace>,
) -> Stateful<Div> {
    let (id, width) = match edge {
        PanelEdge::Sidebar => ("sidebar-edge", columns.sidebar),
        PanelEdge::FilesPanel => ("files-panel-edge", columns.files_panel),
    };
    div()
        .id(id)
        .keeps_clicks_from_title_bar()
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(x + (HAIRLINE_THICKNESS - RESIZE_GRAB_WIDTH) / 2.0))
        .w(px(RESIZE_GRAB_WIDTH))
        .cursor(CursorStyle::ResizeLeftRight)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |workspace, event: &MouseDownEvent, _, _| {
                workspace.take_hold_of_edge(edge, width, event);
            }),
        )
        .on_click(
            cx.listener(move |workspace, event: &ClickEvent, window, cx| {
                if event.click_count() == 2 {
                    workspace.fit_panel(edge, columns.range_of(edge), window, cx);
                }
            }),
        )
        .on_drag(ResizedEdge(edge), |_, _, _, cx| {
            cx.new(|_| EmptyDragPreview)
        })
}

impl Workspace {
    /// A double click on a panel's edge fits it to its rows.
    fn fit_panel(
        &mut self,
        edge: PanelEdge,
        range: RangeInclusive<f32>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        match edge {
            PanelEdge::Sidebar => {
                let rows = self.sidebar.read(cx).fitted_width(window, cx);
                self.sidebar_width = fitted_width(rows, range);
            }
            PanelEdge::FilesPanel => {
                let rows = self
                    .files_panel
                    .update(cx, |panel, cx| panel.fitted_width(window, cx));
                self.files_panel_width = fitted_width(rows, range);
            }
        }
        self.save_panel_width(edge, cx);
        cx.notify();
    }

    fn save_panel_width(&self, edge: PanelEdge, cx: &mut App) {
        let width = match edge {
            PanelEdge::Sidebar => self.sidebar_width,
            PanelEdge::FilesPanel => self.files_panel_width,
        };
        save_width(edge, width, cx);
    }

    /// As dragging its edge there would; `Err` is what a drag could reach.
    pub(crate) fn set_panel_width(
        &mut self,
        edge: PanelEdge,
        width: f64,
        window: &Window,
        cx: &mut Context<Workspace>,
    ) -> Result<(), RangeInclusive<f32>> {
        let range = self.side_columns(window, cx).range_of(edge);
        if !(f64::from(*range.start())..=f64::from(*range.end())).contains(&width) {
            return Err(range);
        }
        match edge {
            PanelEdge::Sidebar => self.sidebar_width = width as f32,
            PanelEdge::FilesPanel => self.files_panel_width = width as f32,
        }
        self.save_panel_width(edge, cx);
        cx.notify();
        Ok(())
    }

    /// The middle of a side column as drawn; `None` for the Files panel off screen.
    pub(crate) fn middle_of_panel(
        &self,
        edge: PanelEdge,
        window: &Window,
        cx: &App,
    ) -> Option<Point<Pixels>> {
        let columns = self.side_columns(window, cx);
        let size = window.viewport_size();
        let x = match edge {
            PanelEdge::Sidebar => columns.sidebar / 2.0,
            PanelEdge::FilesPanel if is_files_panel_on_screen(cx) => {
                f32::from(size.width) - columns.files_panel / 2.0
            }
            PanelEdge::FilesPanel => return None,
        };
        Some(point(px(x), size.height / 2.0))
    }

    pub(super) fn side_columns(&self, window: &Window, cx: &App) -> SideColumnWidths {
        SideColumnWidths::new(
            f32::from(window.viewport_size().width),
            self.sidebar_width,
            is_files_panel_on_screen(cx).then_some(self.files_panel_width),
        )
    }

    fn take_hold_of_edge(&mut self, edge: PanelEdge, width: f32, event: &MouseDownEvent) {
        self.edge_drag = Some(EdgeDrag {
            edge,
            start_width: width,
            start_x: f32::from(event.position.x),
            has_moved: false,
        });
    }

    pub(super) fn drag_edge(
        &mut self,
        x: Pixels,
        range: RangeInclusive<f32>,
        cx: &mut Context<Workspace>,
    ) {
        let Some(drag) = &mut self.edge_drag else {
            return;
        };
        drag.has_moved = true;
        let translation = f32::from(x) - drag.start_x;
        let start = drag.start_width;
        match drag.edge {
            PanelEdge::Sidebar => self.sidebar_width = dragged_width(start, translation, range),
            PanelEdge::FilesPanel => {
                self.files_panel_width = dragged_width(start, -translation, range);
            }
        }
        cx.notify();
    }

    /// A release outside the window drops nothing, so the end of a drag is
    /// seen by there being none.
    pub(super) fn settle_edge_drag(&mut self, cx: &mut App) {
        if cx.has_active_drag() {
            return;
        }
        if let Some(drag) = self.edge_drag.take_if(|drag| drag.has_moved) {
            self.save_panel_width(drag.edge, cx);
        }
    }
}
