//! The sidebar's and the Files panel's widths as drawn, each at most half the
//! room the other leaves, solved together; see Docs/design/files/panel.md.

use std::ops::RangeInclusive;

use crate::files_panel::{MINIMUM_PANEL_WIDTH, panel_width_range};
use crate::panel_widths::PanelEdge;
use crate::sidebar::{MINIMUM_SIDEBAR_WIDTH, sidebar_width_range};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SideColumnWidths {
    window: f32,
    pub(crate) sidebar: f32,
    /// Zero while the panel is shut.
    pub(crate) files_panel: f32,
}

impl SideColumnWidths {
    /// `saved_files_panel` is `None` while the panel is shut. Where both sides
    /// are past half their room the window splits in thirds, the tabs taking one.
    pub(crate) fn new(
        window: f32,
        saved_sidebar: f32,
        saved_files_panel: Option<f32>,
    ) -> SideColumnWidths {
        let Some(saved_panel) = saved_files_panel else {
            let (least, most) = sidebar_width_range(window, 0.0).into_inner();
            return SideColumnWidths {
                window,
                sidebar: saved_sidebar.clamp(least, most),
                files_panel: 0.0,
            };
        };
        let third = window / 3.0;
        let both_fit = saved_sidebar + 2.0 * saved_panel <= window
            && 2.0 * saved_sidebar + saved_panel <= window;
        let (sidebar, files_panel) = if both_fit {
            (saved_sidebar, saved_panel)
        } else if saved_sidebar <= third {
            (saved_sidebar, (window - saved_sidebar) / 2.0)
        } else if saved_panel <= third {
            ((window - saved_panel) / 2.0, saved_panel)
        } else {
            (third, third)
        };
        SideColumnWidths {
            window,
            sidebar: sidebar.max(MINIMUM_SIDEBAR_WIDTH),
            files_panel: files_panel.max(MINIMUM_PANEL_WIDTH),
        }
    }

    /// What dragging `edge` could reach beside the other side as drawn.
    pub(crate) fn range_of(&self, edge: PanelEdge) -> RangeInclusive<f32> {
        match edge {
            PanelEdge::Sidebar => sidebar_width_range(self.window, self.files_panel),
            PanelEdge::FilesPanel => panel_width_range(self.window - self.sidebar),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(window: f32, sidebar: f32, files_panel: Option<f32>) -> (f32, f32) {
        let widths = SideColumnWidths::new(window, sidebar, files_panel);
        (widths.sidebar, widths.files_panel)
    }

    #[test]
    fn sides_that_fit_are_drawn_as_saved() {
        assert_eq!(drawn(1400.0, 248.0, Some(300.0)), (248.0, 300.0));
    }

    #[test]
    fn sides_both_past_half_their_room_share_the_window_in_thirds() {
        assert_eq!(drawn(1200.0, 600.0, Some(500.0)), (400.0, 400.0));
    }

    #[test]
    fn a_side_that_fits_keeps_its_width_and_the_other_takes_half_what_is_left() {
        assert_eq!(drawn(1200.0, 300.0, Some(900.0)), (300.0, 450.0));
        assert_eq!(drawn(1200.0, 900.0, Some(300.0)), (450.0, 300.0));
    }

    #[test]
    fn a_shut_panel_leaves_the_sidebar_half_the_window() {
        assert_eq!(drawn(1200.0, 900.0, None), (600.0, 0.0));
    }

    #[test]
    fn a_window_too_narrow_keeps_each_sides_minimum() {
        assert_eq!(
            drawn(300.0, 600.0, Some(600.0)),
            (MINIMUM_SIDEBAR_WIDTH, MINIMUM_PANEL_WIDTH)
        );
    }

    #[test]
    fn each_sides_range_leaves_room_for_the_other_as_drawn() {
        let open = SideColumnWidths::new(1200.0, 700.0, Some(500.0));
        assert_eq!(open.range_of(PanelEdge::FilesPanel), 250.0..=400.0);
        let panel_fits = SideColumnWidths::new(1200.0, 248.0, Some(300.0));
        assert_eq!(panel_fits.range_of(PanelEdge::Sidebar), 180.0..=450.0);
        let shut = SideColumnWidths::new(1200.0, 320.0, None);
        assert_eq!(shut.range_of(PanelEdge::FilesPanel), 250.0..=440.0);
        assert_eq!(shut.range_of(PanelEdge::Sidebar), 180.0..=600.0);
    }
}
