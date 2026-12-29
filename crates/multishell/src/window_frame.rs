//! Where this machine last left the workspace window, kept beside the state
//! file as it is about this screen, and the least size the window takes.

use std::path::{Path, PathBuf};

use gpui::{
    App, Bounds, Context, DisplayId, Pixels, Size, Task, Window, WindowBounds, point, prelude::*,
    px, size,
};
use multishell_core::file_write::write_atomically_creating_directory;
use multishell_ui::metrics::HEADER_HEIGHT;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::account_folders::state_paths;
use crate::app::log_error;
use crate::owed_save::once_changes_pause;

const INITIAL_WINDOW_SIZE: Size<Pixels> = size(px(1200.0), px(800.0));
pub(crate) const MINIMUM_WINDOW_SIZE: Size<Pixels> = size(px(720.0), px(420.0));
/// How much of the header must show for a window off the screen's side to stay there.
const GRABBABLE_HEADER_WIDTH: f32 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct SavedFrame {
    bounds: Bounds<Pixels>,
    is_maximized: bool,
    screen: Option<Uuid>,
}

#[derive(Clone, Copy)]
struct Screen {
    id: DisplayId,
    uuid: Option<Uuid>,
    whole: Size<Pixels>,
    /// Less the menu bar and the Dock.
    visible: Bounds<Pixels>,
}

/// Where the window opens, and on which screen; `None` is the main one.
pub(crate) struct WindowPlace {
    pub(crate) bounds: WindowBounds,
    pub(crate) screen: Option<DisplayId>,
}

pub(crate) fn frame_file() -> Option<PathBuf> {
    state_paths().map(|paths| paths.window_frame_file())
}

/// Where the last run left the window, else its first size in the middle of the screen.
pub(crate) fn opening_place(cx: &App) -> WindowPlace {
    let saved = frame_file().and_then(|file| saved_frame(&file));
    match saved {
        Some(frame) => reopened(frame, &screens(cx)),
        None => centered(INITIAL_WINDOW_SIZE, cx),
    }
}

pub(crate) fn centered(window_size: Size<Pixels>, cx: &App) -> WindowPlace {
    WindowPlace {
        bounds: WindowBounds::Windowed(Bounds::centered(None, window_size, cx)),
        screen: None,
    }
}

fn screens(cx: &App) -> Vec<Screen> {
    cx.displays()
        .iter()
        .map(|display| Screen {
            id: display.id(),
            uuid: display.uuid().ok(),
            whole: display.bounds().size,
            visible: display.visible_bounds(),
        })
        .collect()
}

/// As it was left, unless its screen is gone or no longer holds it.
fn reopened(frame: SavedFrame, screens: &[Screen]) -> WindowPlace {
    let its_screen = screens
        .iter()
        .find(|screen| screen.uuid.is_some() && screen.uuid == frame.screen);
    let least = frame.bounds.size.max(&MINIMUM_WINDOW_SIZE);
    let left = Bounds::new(frame.bounds.origin, least);
    let (bounds, screen) = match (its_screen, screens.first()) {
        (Some(screen), _) if is_reachable(left, screen) => (left, Some(screen.id)),
        (Some(screen), _) | (None, Some(screen)) => {
            (fitted_to_screen(left, screen.visible), Some(screen.id))
        }
        (None, None) => (left, None),
    };
    WindowPlace {
        bounds: if frame.is_maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        },
        screen,
    }
}

/// Whether enough of its header shows to drag it by, as macOS asks of a window.
fn is_reachable(window: Bounds<Pixels>, screen: &Screen) -> bool {
    let visible = screen.visible;
    let shown_width = window.right().min(visible.right()) - window.left().max(visible.left());
    let fits = window.size.width <= screen.whole.width && window.size.height <= screen.whole.height;
    fits && shown_width >= px(GRABBABLE_HEADER_WIDTH)
        && window.top() >= visible.top()
        && window.top() + px(HEADER_HEIGHT) <= visible.bottom()
}

/// Its top edge kept and its least size held, as a drag of its bottom corner
/// keeps them, cut to the screen and slid back on where it runs off.
pub(crate) fn fitted_to_screen(window: Bounds<Pixels>, visible: Bounds<Pixels>) -> Bounds<Pixels> {
    let most = visible.size.max(&MINIMUM_WINDOW_SIZE);
    let fitted = window.size.max(&MINIMUM_WINDOW_SIZE).min(&most);
    let x = window.left().min(visible.right() - fitted.width);
    let y = window.top().min(visible.bottom() - fitted.height);
    Bounds::new(point(x.max(visible.left()), y.max(visible.top())), fitted)
}

/// Saves the window's frame to `file` each time it settles, and as the app quits.
pub(crate) fn keep<View: 'static>(file: PathBuf, window: &mut Window, cx: &mut Context<View>) {
    let keeper = cx.new(|cx| {
        cx.on_app_quit(|keeper: &mut FrameKeeper, _| {
            keeper.save();
            async {}
        })
        .detach();
        FrameKeeper {
            file,
            unsaved: None,
            owed: None,
        }
    });
    cx.observe_window_bounds(window, move |_, window, cx| {
        if let Some(frame) = current_frame(window, cx) {
            keeper.update(cx, |keeper, cx| keeper.owe_save(frame, cx));
        }
    })
    .detach();
}

struct FrameKeeper {
    file: PathBuf,
    unsaved: Option<SavedFrame>,
    owed: Option<Task<()>>,
}

impl FrameKeeper {
    fn owe_save(&mut self, frame: SavedFrame, cx: &mut Context<FrameKeeper>) {
        self.unsaved = Some(frame);
        let keeper = cx.weak_entity();
        let save = move |cx: &mut App| {
            let _gone = keeper.update(cx, |keeper, _| keeper.save());
        };
        self.owed = Some(once_changes_pause(save, cx));
    }

    fn save(&mut self) {
        if let Some(frame) = self.unsaved.take()
            && let Err(error) = save_frame(&self.file, frame)
        {
            log_error("saving the window's frame", &error);
        }
    }
}

/// In full screen, the frame it goes back to; `None` where X11 does not say.
fn current_frame(window: &Window, cx: &App) -> Option<SavedFrame> {
    let (bounds, is_maximized) = match window.inner_window_bounds() {
        WindowBounds::Fullscreen(bounds) => (bounds, false),
        _ if window.is_fullscreen() => return None,
        WindowBounds::Windowed(bounds) => (bounds, false),
        WindowBounds::Maximized(bounds) => (bounds, true),
    };
    Some(SavedFrame {
        bounds,
        is_maximized,
        screen: window.display(cx).and_then(|display| display.uuid().ok()),
    })
}

fn saved_frame(file: &Path) -> Option<SavedFrame> {
    let text = std::fs::read_to_string(file).ok()?;
    let saved: Value = serde_json::from_str(&text).ok()?;
    let length = |key: &str| {
        let length = saved.get(key)?.as_f64()? as f32;
        length.is_finite().then_some(px(length))
    };
    let frame = SavedFrame {
        bounds: Bounds::new(
            point(length("x")?, length("y")?),
            size(length("width")?, length("height")?),
        ),
        is_maximized: saved.get("isMaximized").and_then(Value::as_bool) == Some(true),
        screen: saved
            .get("screen")
            .and_then(Value::as_str)
            .and_then(|text| text.parse().ok()),
    };
    (frame.bounds.size.width > px(0.0) && frame.bounds.size.height > px(0.0)).then_some(frame)
}

fn save_frame(file: &Path, frame: SavedFrame) -> std::io::Result<()> {
    let SavedFrame {
        bounds,
        is_maximized,
        screen,
    } = frame;
    let saved = json!({
        "x": f32::from(bounds.origin.x),
        "y": f32::from(bounds.origin.y),
        "width": f32::from(bounds.size.width),
        "height": f32::from(bounds.size.height),
        "isMaximized": is_maximized,
        "screen": screen.map(|screen| screen.to_string()),
    });
    write_atomically_creating_directory(file, saved.to_string().as_bytes())
}

#[cfg(test)]
mod tests {
    use gpui::{Empty, TestAppContext, VisualTestContext};
    use multishell_test_support::scratch::scratch_dir;

    use super::*;
    use crate::owed_save::PAUSE_BEFORE_SAVE;

    const LAPTOP: Uuid = Uuid::from_u128(1);
    const MONITOR: Uuid = Uuid::from_u128(2);

    fn frame(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
    }

    fn laptop() -> Screen {
        Screen {
            id: DisplayId::new(1),
            uuid: Some(LAPTOP),
            whole: size(px(1512.0), px(982.0)),
            visible: frame(0.0, 38.0, 1512.0, 904.0),
        }
    }

    fn left_on(screen: Uuid, bounds: Bounds<Pixels>) -> SavedFrame {
        SavedFrame {
            bounds,
            is_maximized: false,
            screen: Some(screen),
        }
    }

    fn reopened_bounds(frame: SavedFrame) -> Bounds<Pixels> {
        reopened(frame, &[laptop()]).bounds.get_bounds()
    }

    #[test]
    fn a_size_the_screen_holds_keeps_the_top_left_corner() {
        let screen = frame(0.0, 0.0, 1512.0, 944.0);
        assert_eq!(
            fitted_to_screen(frame(100.0, 144.0, 1000.0, 700.0), screen),
            frame(100.0, 144.0, 1000.0, 700.0)
        );
    }

    #[test]
    fn a_size_below_the_least_is_raised_to_it() {
        let screen = frame(0.0, 0.0, 1512.0, 944.0);
        assert_eq!(
            fitted_to_screen(frame(100.0, 144.0, 300.0, 200.0), screen),
            frame(100.0, 144.0, 720.0, 420.0)
        );
    }

    #[test]
    fn a_size_larger_than_the_screen_is_cut_to_it_and_kept_on_it() {
        let screen = frame(0.0, 0.0, 1512.0, 944.0);
        assert_eq!(
            fitted_to_screen(frame(600.0, 144.0, 4000.0, 3000.0), screen),
            screen
        );
    }

    #[test]
    fn a_wider_window_near_the_right_edge_moves_left_rather_than_run_off() {
        let screen = frame(0.0, 0.0, 1512.0, 944.0);
        assert_eq!(
            fitted_to_screen(frame(1000.0, 144.0, 1200.0, 600.0), screen),
            frame(312.0, 144.0, 1200.0, 600.0)
        );
    }

    #[test]
    fn a_window_hanging_off_its_screen_reopens_there_while_its_header_can_be_grabbed() {
        let hanging = frame(1400.0, 60.0, 900.0, 600.0);
        assert_eq!(reopened_bounds(left_on(LAPTOP, hanging)), hanging);
        let out_of_reach = frame(1450.0, 60.0, 900.0, 600.0);
        assert_eq!(
            reopened_bounds(left_on(LAPTOP, out_of_reach)),
            frame(612.0, 60.0, 900.0, 600.0)
        );
        let under_the_menu_bar = frame(100.0, 10.0, 900.0, 600.0);
        assert_eq!(
            reopened_bounds(left_on(LAPTOP, under_the_menu_bar)),
            frame(100.0, 38.0, 900.0, 600.0)
        );
    }

    #[test]
    fn a_window_left_on_a_screen_since_unplugged_opens_whole_on_the_main_one() {
        let on_the_monitor = left_on(MONITOR, frame(1300.0, 500.0, 2000.0, 1200.0));
        let place = reopened(on_the_monitor, &[laptop()]);
        assert_eq!(place.screen, Some(laptop().id));
        assert_eq!(place.bounds.get_bounds(), laptop().visible);
    }

    #[test]
    fn a_window_reopens_on_the_screen_it_was_left_on() {
        let monitor = Screen {
            id: DisplayId::new(2),
            uuid: Some(MONITOR),
            ..laptop()
        };
        let place = reopened(
            left_on(MONITOR, frame(10.0, 50.0, 900.0, 600.0)),
            &[laptop(), monitor],
        );
        assert_eq!(place.screen, Some(monitor.id));
    }

    #[test]
    fn a_frame_reads_back_as_saved_and_a_broken_or_empty_one_is_none() {
        let folder = scratch_dir("window-frame");
        let file = folder.path().join("window-frame.json");
        assert_eq!(saved_frame(&file), None);
        let left = SavedFrame {
            is_maximized: true,
            ..left_on(LAPTOP, frame(-20.5, 40.0, 900.0, 600.0))
        };
        save_frame(&file, left).unwrap();
        assert_eq!(saved_frame(&file), Some(left));
        for broken in [
            "{",
            r#"{"x":0,"y":0,"width":900}"#,
            r#"{"x":0,"y":0,"width":0,"height":600}"#,
            r#"{"x":1e300,"y":0,"width":900,"height":600}"#,
        ] {
            std::fs::write(&file, broken).unwrap();
            assert_eq!(saved_frame(&file), None, "{broken}");
        }
    }

    #[test]
    fn a_save_never_cuts_the_last_frame_short_on_its_way_to_the_next() {
        let folder = scratch_dir("window-frame");
        let file = folder.path().join("window-frame.json");
        save_frame(&file, left_on(LAPTOP, frame(0.0, 40.0, 900.0, 600.0))).unwrap();
        let first = std::fs::read_to_string(&file).unwrap();
        let mut already_open = std::fs::File::open(&file).unwrap();

        save_frame(&file, left_on(LAPTOP, frame(0.0, 40.0, 800.0, 500.0))).unwrap();

        let mut still_there = String::new();
        std::io::Read::read_to_string(&mut already_open, &mut still_there).unwrap();
        assert_eq!(still_there, first);
        assert_eq!(saved_size(&file), Some(size(px(800.0), px(500.0))));
    }

    fn kept_window(file: &Path) -> (TestAppContext, VisualTestContext) {
        let mut cx = TestAppContext::single();
        let window = cx.add_window(|window, cx| {
            keep(file.to_path_buf(), window, cx);
            Empty
        });
        let visual = VisualTestContext::from_window(window.into(), &cx);
        (cx, visual)
    }

    fn saved_size(file: &Path) -> Option<Size<Pixels>> {
        saved_frame(file).map(|frame| frame.bounds.size)
    }

    #[test]
    fn a_resized_windows_frame_is_saved_once_it_settles() {
        let folder = scratch_dir("window-frame");
        let file = folder.path().join("window-frame.json");
        let (_cx, visual) = kept_window(&file);

        visual.simulate_resize(size(px(900.0), px(600.0)));
        visual.run_until_parked();
        let while_moving = saved_size(&file);
        visual.executor().advance_clock(PAUSE_BEFORE_SAVE);
        visual.run_until_parked();

        assert_eq!(while_moving, None);
        assert_eq!(saved_size(&file), Some(size(px(900.0), px(600.0))));
    }

    #[test]
    fn a_frame_not_yet_settled_is_saved_as_the_app_quits() {
        let folder = scratch_dir("window-frame");
        let file = folder.path().join("window-frame.json");
        let (cx, visual) = kept_window(&file);

        visual.simulate_resize(size(px(900.0), px(600.0)));
        cx.quit();

        assert_eq!(saved_size(&file), Some(size(px(900.0), px(600.0))));
    }

    #[test]
    fn the_size_of_the_screen_is_not_saved_from_full_screen() {
        let folder = scratch_dir("window-frame");
        let file = folder.path().join("window-frame.json");
        let (_cx, mut visual) = kept_window(&file);
        visual.simulate_resize(size(px(900.0), px(600.0)));
        visual.executor().advance_clock(PAUSE_BEFORE_SAVE);
        visual.run_until_parked();

        visual.update(|window, _| window.toggle_fullscreen());
        visual.simulate_resize(size(px(1920.0), px(1080.0)));
        visual.executor().advance_clock(PAUSE_BEFORE_SAVE);
        visual.run_until_parked();

        assert_eq!(saved_size(&file), Some(size(px(900.0), px(600.0))));
    }
}
