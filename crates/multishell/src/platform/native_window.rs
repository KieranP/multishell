//! The system's window behind one of GPUI's, for what GPUI has no call for:
//! whether it is minimized, and a move.

#[cfg(target_os = "macos")]
use {
    gpui::{Bounds, Pixels},
    objc2_foundation::{NSPoint, NSRect, NSSize},
};

#[cfg(all(target_os = "macos", not(test)))]
pub(crate) use appkit::{is_minimized, place_window};
#[cfg(all(target_os = "macos", not(test)))]
mod appkit {
    use std::ffi::c_void;
    use std::ptr::NonNull;

    use gpui::{App, Bounds, Pixels, Window};
    use objc2::MainThreadMarker;
    use objc2::rc::Retained;
    use objc2_app_kit::{NSApplication, NSWindow};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    use super::native_frame;

    pub(crate) fn is_minimized(window: &Window, _: &App) -> bool {
        view_of(window)
            .and_then(window_holding)
            .is_some_and(|window| window.isMiniaturized())
    }

    /// Gives the window `frame`, in points from the top left of its screen, once
    /// the app is no longer borrowed: AppKit calls back into it from here.
    pub(crate) fn place_window(window: &mut Window, frame: Bounds<Pixels>, cx: &mut App) {
        let Some(view) = view_of(window) else {
            return window.resize(frame.size);
        };
        let before = window.bounds();
        cx.spawn(async move |_| {
            if let Some(window) = window_holding(view) {
                window.setFrame_display(native_frame(window.frame(), before, frame), true);
            }
        })
        .detach();
    }

    /// The view GPUI draws the window in, as an address to compare and never read.
    fn view_of(window: &Window) -> Option<NonNull<c_void>> {
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::AppKit(handle) => Some(handle.ns_view),
            _ => None,
        }
    }

    fn window_holding(view: NonNull<c_void>) -> Option<Retained<NSWindow>> {
        let app = NSApplication::sharedApplication(MainThreadMarker::new()?);
        app.windows().into_iter().find(|window| {
            window.contentView().is_some_and(|content| {
                let mut inner = content.subviews().into_iter();
                inner.any(|it| Retained::as_ptr(&it).cast() == view.as_ptr().cast_const())
            })
        })
    }
}

/// `native` changed as `before` is to `after`: AppKit places a window by its
/// bottom left corner, counting up.
#[cfg(target_os = "macos")]
fn native_frame(native: NSRect, before: Bounds<Pixels>, after: Bounds<Pixels>) -> NSRect {
    let points = |length: Pixels| f64::from(f32::from(length));
    let size = NSSize::new(points(after.size.width), points(after.size.height));
    let top = native.origin.y + native.size.height - points(after.top() - before.top());
    let left = native.origin.x + points(after.left() - before.left());
    NSRect::new(NSPoint::new(left, top - size.height), size)
}

#[cfg(all(target_os = "linux", not(test)))]
pub(crate) use linux::{is_minimized, place_window};
#[cfg(all(target_os = "linux", not(test)))]
mod linux {
    use gpui::{App, Bounds, Pixels, Window};

    /// Neither X11 nor Wayland tells GPUI it from a covered window.
    pub(crate) fn is_minimized(_: &Window, _: &App) -> bool {
        false
    }

    /// Sizes it where it is, as Wayland lets no app place its own window.
    pub(crate) fn place_window(window: &mut Window, frame: Bounds<Pixels>, _: &mut App) {
        window.resize(frame.size);
    }
}

#[cfg(test)]
pub(crate) use faked::{is_minimized, minimize_for_test, place_window, places_asked_for_test};

#[cfg(test)]
mod faked {
    use gpui::{AnyWindowHandle, App, Bounds, Global, Pixels, Window};

    #[derive(Default)]
    struct Faked {
        minimized: Option<AnyWindowHandle>,
        places_asked: Vec<Bounds<Pixels>>,
    }

    impl Global for Faked {}

    pub(crate) fn is_minimized(window: &Window, cx: &App) -> bool {
        cx.try_global::<Faked>()
            .is_some_and(|faked| faked.minimized == Some(window.window_handle()))
    }

    pub(crate) fn place_window(window: &mut Window, frame: Bounds<Pixels>, cx: &mut App) {
        cx.default_global::<Faked>().places_asked.push(frame);
        window.resize(frame.size);
    }

    pub(crate) fn minimize_for_test(window: AnyWindowHandle, cx: &mut App) {
        cx.default_global::<Faked>().minimized = Some(window);
    }

    pub(crate) fn places_asked_for_test(cx: &App) -> Vec<Bounds<Pixels>> {
        cx.try_global::<Faked>()
            .map(|faked| faked.places_asked.clone())
            .unwrap_or_default()
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use gpui::{point, px, size};

    use super::*;

    #[test]
    fn a_frame_keeps_its_top_edge_as_it_grows_and_moves_by_what_the_window_moves_by() {
        let native = NSRect::new(NSPoint::new(1100.0, 82.0), NSSize::new(800.0, 600.0));
        let before = Bounds::new(point(px(1100.0), px(300.0)), size(px(800.0), px(600.0)));

        let grown = Bounds::new(before.origin, size(px(820.0), px(650.0)));
        let slid = Bounds::new(point(px(312.0), px(244.0)), size(px(1200.0), px(700.0)));

        assert_eq!(
            native_frame(native, before, grown),
            NSRect::new(NSPoint::new(1100.0, 32.0), NSSize::new(820.0, 650.0))
        );
        assert_eq!(
            native_frame(native, before, slid),
            NSRect::new(NSPoint::new(312.0, 38.0), NSSize::new(1200.0, 700.0))
        );
    }
}
