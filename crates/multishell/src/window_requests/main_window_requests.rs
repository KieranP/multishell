//! `window size`, `full-screen`, `sidebar-width` and `panel-width`.

use gpui::{App, Bounds, px, size};
use multishell_daemon::control::{ControlRefusal, ResizablePanel};
use multishell_platform::{bring_app_forward, place_window};

use super::lookups::in_main_window;
use super::main_window_state::{MainWindowState, require_window_shown};
use crate::window_frame::fitted_to_screen;
use crate::workspace::panel_widths::PanelEdge;

pub(super) fn resize_window(width: f64, height: f64, cx: &mut App) -> Result<(), ControlRefusal> {
    in_main_window(cx, |_, window, cx| {
        if window.is_fullscreen() {
            return Err(ControlRefusal::WindowInFullScreen {});
        }
        MainWindowState::of(window, cx).require_sizable()?;
        let asked = size(px(width as f32), px(height as f32));
        let at_its_corner = Bounds::new(window.bounds().origin, asked);
        let fitted = window.display(cx).map_or(at_its_corner, |screen| {
            fitted_to_screen(at_its_corner, screen.visible_bounds())
        });
        place_window(window, fitted, cx);
        Ok(())
    })?
}

pub(super) fn bring_forward(cx: &mut App) -> Result<(), ControlRefusal> {
    require_window_shown()?;
    in_main_window(cx, |_, window, _| window.activate_window())?;
    bring_app_forward(cx);
    Ok(())
}

pub(super) fn set_full_screen(is_on: bool, cx: &mut App) -> Result<(), ControlRefusal> {
    require_window_shown()?;
    in_main_window(cx, |_, window, cx| {
        MainWindowState::of(window, cx).require_sizable()?;
        if window.is_fullscreen() != is_on {
            window.toggle_fullscreen();
        }
        Ok(())
    })?
}

pub(super) fn set_panel_width(
    panel: ResizablePanel,
    width: f64,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    in_main_window(cx, |workspace, window, cx| {
        workspace.set_panel_width(edge_of(panel), width, window, cx)
    })?
    .map_err(|range| ControlRefusal::WidthOutOfRange {
        minimum: f64::from(*range.start()),
        maximum: f64::from(*range.end()),
    })
}

pub(super) fn edge_of(panel: ResizablePanel) -> PanelEdge {
    match panel {
        ResizablePanel::Sidebar => PanelEdge::Sidebar,
        ResizablePanel::FilesPanel => PanelEdge::FilesPanel,
    }
}

#[cfg(test)]
mod tests {
    use gpui::{
        Pixels, Size, TestAppContext, VisualTestContext, WindowBounds, WindowHandle, WindowOptions,
        point, prelude::*,
    };
    use multishell_core::model::worktree::WorktreeId;
    use multishell_platform::places_asked_for_test;

    use super::*;
    use crate::workspace::Workspace;
    use crate::workspace::tests::{REPOSITORY, store_with_one_project, window_over};
    use crate::workspace_state::change;

    fn main_window_sized(width: f32) -> (TestAppContext, WindowHandle<Workspace>) {
        let (_folder, mut store) = store_with_one_project();
        store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
        let (cx, window) = window_over(store);
        let visual = VisualTestContext::from_window(window.into(), &cx);
        visual.simulate_resize(size(px(width), px(800.0)));
        visual.run_until_parked();
        (cx, window)
    }

    fn out_of_range(minimum: f64, maximum: f64) -> Result<(), ControlRefusal> {
        Err(ControlRefusal::WidthOutOfRange { minimum, maximum })
    }

    fn window_size(window: WindowHandle<Workspace>, cx: &mut TestAppContext) -> Size<Pixels> {
        window
            .update(cx, |_, window, _| window.bounds().size)
            .unwrap()
    }

    #[test]
    fn a_window_takes_the_size_asked_held_to_its_least_and_its_screen() {
        let (mut cx, window) = main_window_sized(1200.0);
        for (asked, taken) in [
            ((900.0, 600.0), size(px(900.0), px(600.0))),
            ((300.0, 200.0), size(px(720.0), px(420.0))),
            ((4000.0, 3000.0), size(px(1920.0), px(1080.0))),
        ] {
            let reply = cx.update(|cx| resize_window(asked.0, asked.1, cx));
            assert_eq!(reply, Ok(()));
            assert_eq!(window_size(window, &mut cx), taken, "{asked:?}");
        }
    }

    #[test]
    fn a_window_grown_past_its_screens_edge_is_slid_back_onto_it() {
        let (mut cx, maximized) = main_window_sized(1200.0);
        maximized
            .update(&mut cx, |_, window, _| window.remove_window())
            .unwrap();
        let near_the_corner = Bounds::new(point(px(1000.0), px(300.0)), size(px(800.0), px(600.0)));
        cx.update(|cx| {
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(near_the_corner)),
                ..WindowOptions::default()
            };
            let opening = cx.open_window(options, |window, cx| {
                cx.new(|cx| Workspace::new(window, cx))
            });
            opening.detach();
        });
        cx.run_until_parked();

        let reply = cx.update(|cx| resize_window(1500.0, 900.0, cx));

        assert_eq!(reply, Ok(()));
        let slid_back = Bounds::new(point(px(420.0), px(180.0)), size(px(1500.0), px(900.0)));
        assert_eq!(cx.read(places_asked_for_test), [slid_back]);
    }

    #[test]
    fn a_window_behind_another_comes_forward_and_none_to_bring_is_refused() {
        let no_window_yet = TestAppContext::single().update(bring_forward);
        let (mut cx, window) = main_window_sized(1200.0);
        let other = cx.add_window(|_, _| gpui::Empty);
        other
            .update(&mut cx, |_, window, _| window.activate_window())
            .unwrap();
        cx.run_until_parked();

        let reply = cx.update(bring_forward);
        cx.run_until_parked();

        assert_eq!(no_window_yet, Err(ControlRefusal::NoWindow {}));
        assert_eq!(reply, Ok(()));
        let front = cx.update(|cx| cx.active_window().map(|it| it.window_id()));
        assert_eq!(front, Some(window.window_id()));
    }

    #[test]
    fn full_screen_goes_on_once_and_off_and_takes_no_size_while_on() {
        let (mut cx, window) = main_window_sized(1200.0);
        let is_full_screen = |cx: &mut TestAppContext| {
            window
                .update(cx, |_, window, _| window.is_fullscreen())
                .unwrap()
        };

        for _ in 0..2 {
            let reply = cx.update(|cx| set_full_screen(true, cx));
            assert_eq!(reply, Ok(()));
            assert!(is_full_screen(&mut cx));
        }
        assert_eq!(
            cx.update(|cx| resize_window(900.0, 600.0, cx)),
            Err(ControlRefusal::WindowInFullScreen {})
        );
        cx.update(|cx| set_full_screen(false, cx)).unwrap();

        assert!(!is_full_screen(&mut cx));
    }

    #[test]
    fn a_panels_width_is_taken_within_what_a_drag_could_reach() {
        let (cx, _window) = main_window_sized(1200.0);
        cx.update(|cx| change(cx, |store| store.set_shows_files_panel(false)));
        let set = |panel, width| cx.update(|cx| set_panel_width(panel, width, cx));

        assert_eq!(
            set(ResizablePanel::Sidebar, 100_000.0),
            out_of_range(180.0, 600.0)
        );
        assert_eq!(set(ResizablePanel::Sidebar, 320.0), Ok(()));
        assert_eq!(
            set(ResizablePanel::FilesPanel, 50.0),
            out_of_range(250.0, 440.0)
        );
        assert_eq!(set(ResizablePanel::FilesPanel, 440.0), Ok(()));
    }

    #[test]
    fn a_sidebar_is_held_to_the_room_an_open_files_panel_leaves() {
        let (cx, _window) = main_window_sized(1200.0);
        cx.update(|cx| change(cx, |store| store.set_shows_files_panel(true)));
        let set = |panel, width| cx.update(|cx| set_panel_width(panel, width, cx));

        assert_eq!(set(ResizablePanel::FilesPanel, 300.0), Ok(()));

        assert_eq!(
            set(ResizablePanel::Sidebar, 1_000.0),
            out_of_range(180.0, 450.0)
        );
    }

    #[test]
    fn a_closed_window_takes_no_width_or_full_screen() {
        let cx = TestAppContext::single();
        let refused = Err(ControlRefusal::NoWindow {});
        cx.update(|cx| {
            assert_eq!(set_full_screen(true, cx), refused);
            assert_eq!(
                set_panel_width(ResizablePanel::FilesPanel, 300.0, cx),
                refused
            );
        });
    }
}
