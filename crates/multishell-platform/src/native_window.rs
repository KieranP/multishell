//! The system's window behind one of GPUI's, for what GPUI has no call for: whether it is
//! minimized, a move, its light or dark, and the colours its layer is drawn in.

#[cfg(target_os = "macos")]
use {
    gpui::{Bounds, Pixels},
    objc2_foundation::{NSPoint, NSRect, NSSize},
};

#[cfg(all(target_os = "macos", any(test, not(feature = "test-support"))))]
pub(crate) use appkit::drawn_layer;
#[cfg(target_os = "macos")]
pub(crate) use appkit::native_window;
#[cfg(all(target_os = "macos", not(feature = "test-support")))]
pub(crate) use appkit::show_frame;
#[cfg(all(target_os = "macos", not(feature = "test-support")))]
pub use appkit::{
    is_minimized, place_window, prepare_drawn_layer, release_spare_buffers,
    set_close_button_enabled, set_native_controls_dark,
};
#[cfg(target_os = "macos")]
mod appkit {
    use std::ffi::c_void;
    use std::ptr::NonNull;

    use gpui::{App, Bounds, Pixels, Task, Window};
    use objc2::rc::Retained;
    use objc2_app_kit::{
        NSAppearanceCustomization, NSColorSpace, NSView, NSWindow, NSWindowButton,
    };
    use objc2_core_foundation::CGSize;
    use objc2_quartz_core::{CALayer, CAMetalLayer};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    use super::native_frame;
    use crate::light_or_dark::appearance;
    use crate::shared_application::shared_application;

    pub fn is_minimized(window: &Window, _: &App) -> bool {
        native_window(window).is_some_and(|window| window.isMiniaturized())
    }

    pub(crate) fn native_window(window: &Window) -> Option<Retained<NSWindow>> {
        window_holding(view_of(window)?)
    }

    /// Gives the window `frame`, in points from the top left of its screen, once
    /// the app is no longer borrowed: AppKit calls back into it from here.
    pub fn place_window(window: &mut Window, frame: Bounds<Pixels>, cx: &mut App) {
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

    /// The window's native alerts and menus take this over the system's light or
    /// dark, once the app is no longer borrowed: AppKit calls back into it from here.
    pub fn set_native_controls_dark(is_dark: bool, window: &Window, cx: &mut App) {
        let Some(view) = view_of(window) else {
            return;
        };
        cx.spawn(async move |_| {
            let appearance = appearance(is_dark);
            if let Some(window) = window_holding(view) {
                window.setAppearance(appearance.as_deref());
            }
        })
        .detach();
    }

    /// AppKit greys it under a sheet of its own, and knows nothing of one GPUI draws.
    pub fn set_close_button_enabled(is_enabled: bool, window: &Window, _: &mut App) {
        let button = native_window(window)
            .and_then(|it| it.standardWindowButton(NSWindowButton::CloseButton));
        if let Some(button) = button {
            button.setEnabled(is_enabled);
        }
    }

    /// Once for each window, after GPUI has made it.
    pub fn prepare_drawn_layer(window: &Window) {
        if let Some(layer) = metal_layer(window) {
            match_colors(&layer);
        }
    }

    /// Gives back the buffers a window at rest is not showing, 16 MB each on a laptop's screen.
    /// The next frames make them again, about 2 ms for the first.
    pub fn release_spare_buffers(window: &Window, _: &mut App) {
        if let Some(layer) = metal_layer(window) {
            drop_spare_drawables(&layer);
        }
    }

    /// A layer lets go of every drawable it is not showing as its size changes, and of none for
    /// a lower `maximumDrawableCount`.
    pub(super) fn drop_spare_drawables(layer: &CAMetalLayer) {
        let size = layer.drawableSize();
        layer.setDrawableSize(CGSize::new(1.0, 1.0));
        layer.setDrawableSize(size);
    }

    fn metal_layer(window: &Window) -> Option<Retained<CAMetalLayer>> {
        drawn_layer(window)?.downcast::<CAMetalLayer>().ok()
    }

    /// Has the window draw a frame now, which one out of sight is never asked for. It runs once
    /// the app is no longer borrowed: AppKit calls back into it from here.
    pub(crate) fn show_frame(window: &mut Window, cx: &App) -> Task<()> {
        window.refresh();
        let layer = drawn_layer(window);
        cx.spawn(async move |_| {
            if let Some(layer) = layer {
                layer.setNeedsDisplay();
                layer.displayIfNeeded();
            }
        })
    }

    /// GPUI draws in sRGB and names no colour space, so a wide display would
    /// show every colour more saturated than it is.
    pub(super) fn match_colors(layer: &CAMetalLayer) {
        let space = NSColorSpace::sRGBColorSpace().CGColorSpace();
        layer.setColorspace(space.as_deref());
    }

    /// What GPUI draws the window in.
    pub(crate) fn drawn_layer(window: &Window) -> Option<Retained<CALayer>> {
        let view = view_of(window)?;
        drawn_view(&*window_holding(view)?, view)?.layer()
    }

    /// The view GPUI draws the window in, as an address to compare and never read.
    fn view_of(window: &Window) -> Option<NonNull<c_void>> {
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::AppKit(handle) => Some(handle.ns_view),
            _ => None,
        }
    }

    fn window_holding(view: NonNull<c_void>) -> Option<Retained<NSWindow>> {
        let mut windows = shared_application()?.windows().into_iter();
        windows.find(|window| drawn_view(window, view).is_some())
    }

    fn drawn_view(window: &NSWindow, view: NonNull<c_void>) -> Option<Retained<NSView>> {
        let mut inner = window.contentView()?.subviews().into_iter();
        inner.find(|it| Retained::as_ptr(it).cast() == view.as_ptr().cast_const())
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn points(length: Pixels) -> f64 {
    f64::from(f32::from(length))
}

/// `native` changed as `before` is to `after`: AppKit places a window by its
/// bottom left corner, counting up.
#[cfg(target_os = "macos")]
fn native_frame(native: NSRect, before: Bounds<Pixels>, after: Bounds<Pixels>) -> NSRect {
    let size = NSSize::new(points(after.size.width), points(after.size.height));
    let top = native.origin.y + native.size.height - points(after.top() - before.top());
    let left = native.origin.x + points(after.left() - before.left());
    NSRect::new(NSPoint::new(left, top - size.height), size)
}

#[cfg(all(target_os = "linux", not(feature = "test-support")))]
pub use linux::{
    is_minimized, place_window, prepare_drawn_layer, release_spare_buffers,
    set_close_button_enabled, set_native_controls_dark,
};
#[cfg(all(target_os = "linux", not(feature = "test-support")))]
mod linux {
    use gpui::{App, Bounds, Pixels, Window};

    /// GPUI draws every control here itself.
    pub fn set_native_controls_dark(_: bool, _: &Window, _: &mut App) {}

    /// The title bar is the window manager's.
    pub fn set_close_button_enabled(_: bool, _: &Window, _: &mut App) {}

    /// The driver's to choose, through wgpu.
    pub fn prepare_drawn_layer(_: &Window) {}

    /// The driver's too.
    pub fn release_spare_buffers(_: &Window, _: &mut App) {}

    /// Neither X11 nor Wayland tells GPUI it from a covered window.
    pub fn is_minimized(_: &Window, _: &App) -> bool {
        false
    }

    /// Sizes it where it is, as Wayland lets no app place its own window.
    pub fn place_window(window: &mut Window, frame: Bounds<Pixels>, _: &mut App) {
        window.resize(frame.size);
    }
}

#[cfg(feature = "test-support")]
pub use fake::{
    are_native_controls_dark_for_test, is_close_button_enabled_for_test, is_minimized,
    minimize_for_test, place_window, places_asked_for_test, prepare_drawn_layer,
    release_spare_buffers, set_close_button_enabled, set_native_controls_dark,
    spare_buffer_releases_for_test,
};

#[cfg(all(target_os = "macos", feature = "test-support"))]
pub(crate) use fake::show_frame;

#[cfg(feature = "test-support")]
mod fake {
    #[cfg(target_os = "macos")]
    use gpui::Task;
    use gpui::{AnyWindowHandle, App, Bounds, Global, Pixels, Window};

    #[derive(Default)]
    struct FakeWindowState {
        minimized: Option<AnyWindowHandle>,
        places_asked: Vec<Bounds<Pixels>>,
        dark_controls: Option<(AnyWindowHandle, bool)>,
        disabled_close_button: Option<AnyWindowHandle>,
        spare_buffer_releases: usize,
    }

    impl Global for FakeWindowState {}

    pub fn set_native_controls_dark(is_dark: bool, window: &Window, cx: &mut App) {
        cx.default_global::<FakeWindowState>().dark_controls =
            Some((window.window_handle(), is_dark));
    }

    /// `None` where the window was never told.
    pub fn are_native_controls_dark_for_test(window: AnyWindowHandle, cx: &App) -> Option<bool> {
        let (told, is_dark) = cx.try_global::<FakeWindowState>()?.dark_controls?;
        (told == window).then_some(is_dark)
    }

    pub fn set_close_button_enabled(is_enabled: bool, window: &Window, cx: &mut App) {
        cx.default_global::<FakeWindowState>().disabled_close_button =
            (!is_enabled).then_some(window.window_handle());
    }

    pub fn is_close_button_enabled_for_test(window: AnyWindowHandle, cx: &App) -> bool {
        cx.try_global::<FakeWindowState>()
            .is_none_or(|state| state.disabled_close_button != Some(window))
    }

    pub fn prepare_drawn_layer(_: &Window) {}

    pub fn release_spare_buffers(_: &Window, cx: &mut App) {
        cx.default_global::<FakeWindowState>().spare_buffer_releases += 1;
    }

    pub fn spare_buffer_releases_for_test(cx: &App) -> usize {
        cx.try_global::<FakeWindowState>()
            .map_or(0, |state| state.spare_buffer_releases)
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn show_frame(_: &mut Window, _: &App) -> Task<()> {
        Task::ready(())
    }

    pub fn is_minimized(window: &Window, cx: &App) -> bool {
        cx.try_global::<FakeWindowState>()
            .is_some_and(|state| state.minimized == Some(window.window_handle()))
    }

    pub fn place_window(window: &mut Window, frame: Bounds<Pixels>, cx: &mut App) {
        cx.default_global::<FakeWindowState>()
            .places_asked
            .push(frame);
        window.resize(frame.size);
    }

    pub fn minimize_for_test(window: AnyWindowHandle, cx: &mut App) {
        cx.default_global::<FakeWindowState>().minimized = Some(window);
    }

    pub fn places_asked_for_test(cx: &App) -> Vec<Bounds<Pixels>> {
        cx.try_global::<FakeWindowState>()
            .map(|state| state.places_asked.clone())
            .unwrap_or_default()
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use gpui::{point, px, size};
    use objc2_core_foundation::CGSize;
    use objc2_core_graphics::CGColorSpace;
    use objc2_quartz_core::CAMetalLayer;

    use super::appkit::{drop_spare_drawables, match_colors};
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

    #[test]
    fn a_layer_whose_spare_buffers_went_draws_at_the_size_it_had() {
        let layer = CAMetalLayer::new();
        let size = CGSize::new(2560.0, 1600.0);
        layer.setDrawableSize(size);

        drop_spare_drawables(&layer);

        assert_eq!(layer.drawableSize(), size);
    }

    #[test]
    fn a_layer_with_no_colour_space_of_its_own_is_shown_as_srgb() {
        let layer = CAMetalLayer::new();
        assert!(layer.colorspace().is_none());
        match_colors(&layer);
        let space = layer.colorspace().unwrap();
        let name = CGColorSpace::name(Some(&space)).unwrap();
        assert_eq!(name.to_string(), "kCGColorSpaceSRGB");
    }
}
