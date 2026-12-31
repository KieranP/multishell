//! What the chrome is drawn in: the theme in force, the sizes the UI font
//! gives, and its family. One global, read by every view as it renders.

use gpui::{App, Global, SharedString, Window, WindowAppearance, WindowId};

use crate::metrics::Metrics;
use crate::theme::Theme;

pub struct Appearance {
    pub theme: &'static Theme,
    pub metrics: Metrics,
    pub ui_font_family: SharedString,
}

impl Global for Appearance {}

#[cfg(any(test, feature = "test-support"))]
pub fn set_default_appearance_for_test(cx: &mut App) {
    cx.set_global(Appearance {
        theme: crate::theme::default_theme(),
        metrics: Metrics::new(crate::metrics::DEFAULT_UI_FONT_SIZE),
        ui_font_family: crate::fonts::platform_ui_font_family(cx),
    });
}

/// The window the theme draws; any other follows the system.
struct ThemedWindow(WindowId);

impl Global for ThemedWindow {}

pub fn draw_window_in_theme(window: &Window, cx: &mut App) {
    cx.set_global(ThemedWindow(window.window_handle().window_id()));
}

/// Whether the sheets, alerts and system controls in `window` are dark.
pub(crate) fn is_window_dark(window: &Window, cx: &App) -> bool {
    let id = window.window_handle().window_id();
    let is_themed = cx.try_global::<ThemedWindow>().is_some_and(|it| it.0 == id);
    match cx.try_global::<Appearance>() {
        Some(appearance) if is_themed => appearance.theme.is_dark(),
        _ => is_system_dark(window.appearance()),
    }
}

/// `appearance` as a window gives it, which follows the system.
pub fn is_system_dark(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}
