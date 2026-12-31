//! The colours that follow the accent chosen in System Settings, as AppKit draws them.

use std::cell::Cell;
use std::thread::LocalKey;
use std::time::{Duration, Instant};

use block2::RcBlock;
use gpui::Rgba;
use objc2::rc::Retained;
use objc2_app_kit::{NSColor, NSColorSpace};

use crate::light_or_dark::appearance;

/// A read takes about 80 µs in a debug build, and each ticked box in a list asks.
const KEPT_FOR: Duration = Duration::from_secs(1);

/// In the light appearance, then in the dark one: a colour differs a little between them.
type LastRead = Cell<[Option<(Instant, Rgba)>; 2]>;

thread_local! {
    static LAST_ACCENT: LastRead = const { Cell::new([None; 2]) };
    static LAST_FOCUS_RING: LastRead = const { Cell::new([None; 2]) };
}

pub(super) fn accent_color_now(is_dark: bool) -> Option<Rgba> {
    kept_or_read(&LAST_ACCENT, NSColor::controlAccentColor, is_dark)
}

pub(super) fn focus_ring_color_now(is_dark: bool) -> Option<Rgba> {
    kept_or_read(
        &LAST_FOCUS_RING,
        NSColor::keyboardFocusIndicatorColor,
        is_dark,
    )
}

fn kept_or_read(
    last_read: &'static LocalKey<LastRead>,
    named_color: fn() -> Retained<NSColor>,
    is_dark: bool,
) -> Option<Rgba> {
    let mut kept = last_read.get();
    let [in_light, in_dark] = &mut kept;
    let kept_here = if is_dark { in_dark } else { in_light };
    if let Some((read_at, color)) = *kept_here
        && read_at.elapsed() < KEPT_FOR
    {
        return Some(color);
    }
    let color = read(named_color, is_dark)?;
    *kept_here = Some((Instant::now(), color));
    last_read.set(kept);
    Some(color)
}

fn read(named_color: fn() -> Retained<NSColor>, is_dark: bool) -> Option<Rgba> {
    let appearance = appearance(is_dark)?;
    let color = Cell::new(None);
    let read = RcBlock::new(|| color.set(as_drawn_now(&named_color())));
    appearance.performAsCurrentDrawingAppearance(&read);
    color.get()
}

fn as_drawn_now(color: &NSColor) -> Option<Rgba> {
    let color = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    Some(Rgba {
        r: color.redComponent() as f32,
        g: color.greenComponent() as f32,
        b: color.blueComponent() as f32,
        a: color.alphaComponent() as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appkit_gives_an_accent_colour_in_each_appearance() {
        for is_dark in [false, true] {
            let color = accent_color_now(is_dark).unwrap();
            assert_eq!(accent_color_now(is_dark), Some(color));
            let parts = [color.r, color.g, color.b];
            assert!(parts.iter().all(|it| (0.0..=1.0).contains(it)), "{color:?}");
        }
    }

    #[test]
    fn appkits_focus_ring_is_half_clear_and_not_the_accent_faded() {
        for is_dark in [false, true] {
            let ring = focus_ring_color_now(is_dark).unwrap();
            assert!((0.4..0.6).contains(&ring.a), "{ring:?}");
            assert_ne!(Rgba { a: 1.0, ..ring }, accent_color_now(is_dark).unwrap());
        }
    }
}
