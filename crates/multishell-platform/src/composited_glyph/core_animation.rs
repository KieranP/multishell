//! Core Animation moves a layer in the window server, so the app draws nothing for it.
//! docs/develop/unsafe-code.md lists the safe ways tried.
#![expect(
    unsafe_code,
    reason = "nothing checks the type of an animation's values"
)]

use std::cell::Cell;

use gpui::{App, Pixels, Window};
use objc2::rc::Retained;
use objc2_app_kit::NSBezierPath;
use objc2_foundation::{NSNumber, NSPoint, NSString, ns_string};
use objc2_quartz_core::{
    CABasicAnimation, CACurrentMediaTime, CALayer, CAMediaTiming, CAMediaTimingFunction,
    CAShapeLayer,
};

use super::{GlyphMotion, GlyphStroke, PlacedGlyph};
use crate::layers_over_window::{layer_color, native_rect, rect_in_window, without_easing};
use crate::native_window::{drawn_layer, points};

/// Each of Core Animation's constants holds this text, and reading one is `unsafe`.
const ROUND_ENDS: &str = "round";
const SLOW_AT_BOTH_ENDS: &str = "easeInEaseOut";

pub struct CompositedGlyph {
    /// Cuts the glyph off where the list it is in ends.
    clip: Retained<CALayer>,
    glyph: Retained<CAShapeLayer>,
    shown: Cell<Option<Shown>>,
}

#[derive(Clone, Copy, PartialEq)]
struct Shown {
    glyph: PlacedGlyph,
    /// AppKit counts up from the window's bottom.
    window_height: Pixels,
    scale: f32,
}

impl CompositedGlyph {
    /// `None` where the window has no layer to add one to.
    pub fn new(motion: GlyphMotion, window: &Window, _: &mut App) -> Option<Self> {
        let drawn = drawn_layer(window)?;
        let glyph = Self::outside(motion);
        without_easing(|| {
            // Inside it `y` counts down, as GPUI's does.
            glyph.clip.setGeometryFlipped(!drawn.contentsAreFlipped());
            drawn.addSublayer(&glyph.clip);
        });
        Some(glyph)
    }

    fn outside(motion: GlyphMotion) -> Self {
        let clip = CALayer::layer();
        let glyph = CAShapeLayer::layer();
        without_easing(|| {
            clip.setMasksToBounds(true);
            clip.setHidden(true);
            glyph.setFillColor(None);
            glyph.setLineCap(ns_string!(ROUND_ENDS));
            glyph.addAnimation_forKey(&animation(motion), Some(ns_string!("motion")));
            clip.addSublayer(&glyph);
        });
        Self {
            clip,
            glyph,
            shown: Cell::new(None),
        }
    }

    pub fn show(&self, glyph: PlacedGlyph, window: &Window) {
        self.follow(Shown {
            glyph,
            window_height: window.viewport_size().height,
            scale: window.scale_factor(),
        });
    }

    fn follow(&self, shown: Shown) {
        if self.shown.replace(Some(shown)) != Some(shown) {
            without_easing(|| self.lay_out(shown));
        }
    }

    pub fn hide(&self) {
        if self.shown.take().is_some() {
            without_easing(|| self.clip.setHidden(true));
        }
    }

    fn lay_out(&self, shown: Shown) {
        let place = shown.glyph;
        let seen = place.bounds.intersect(&place.clip);
        // `new` flips it where the window's own layer counts up.
        let counts_from_top = !self.clip.isGeometryFlipped();
        self.clip
            .setFrame(rect_in_window(seen, shown.window_height, counts_from_top));
        let mut within = place.bounds;
        within.origin -= seen.origin;
        self.glyph.setFrame(native_rect(within));
        let side = points(place.bounds.size.width);
        self.glyph
            .setPath(Some(&outline(place.stroke, side).CGPath()));
        self.glyph
            .setLineWidth(f64::from(place.stroke.width) * side);
        self.glyph.setContentsScale(f64::from(shown.scale));
        self.glyph.setStrokeColor(Some(&layer_color(place.color)));
        self.clip.setHidden(seen.is_empty());
    }
}

impl Drop for CompositedGlyph {
    fn drop(&mut self) {
        without_easing(|| self.clip.removeFromSuperlayer());
    }
}

/// Begun on a whole period, so glyphs added at different moments move in step.
fn animation(motion: GlyphMotion) -> Retained<CABasicAnimation> {
    let (path, period) = match motion {
        GlyphMotion::Turning { period } => ("transform.rotation.z", period),
        GlyphMotion::Fading { period, .. } => ("opacity", period),
    };
    let animation = CABasicAnimation::animationWithKeyPath(Some(&NSString::from_str(path)));
    let period = period.as_secs_f64();
    match motion {
        GlyphMotion::Turning { .. } => {
            let turn = NSNumber::new_f64(std::f64::consts::TAU);
            // SAFETY: a rotation takes an `NSNumber`, in radians.
            unsafe { animation.setByValue(Some(&turn)) };
            animation.setDuration(period);
        }
        GlyphMotion::Fading { faintest, .. } => {
            // SAFETY: an opacity takes an `NSNumber`.
            unsafe { animation.setFromValue(Some(&NSNumber::new_f64(1.0))) };
            // SAFETY: as above.
            unsafe { animation.setToValue(Some(&NSNumber::new_f32(faintest))) };
            animation.setDuration(period / 2.0);
            animation.setAutoreverses(true);
            let ease = CAMediaTimingFunction::functionWithName(ns_string!(SLOW_AT_BOTH_ENDS));
            animation.setTimingFunction(Some(&ease));
        }
    }
    animation.setRepeatCount(f32::INFINITY);
    animation.setRemovedOnCompletion(false);
    let now = CACurrentMediaTime();
    animation.setBeginTime(now - now % period);
    animation
}

/// In a square of `side` where `y` counts down, which turns AppKit's angles clockwise.
fn outline(stroke: GlyphStroke, side: f64) -> Retained<NSBezierPath> {
    let path = NSBezierPath::bezierPath();
    let centre = NSPoint::new(side / 2.0, side / 2.0);
    let radius = f64::from(stroke.radius) * side;
    for &(start, end) in stroke.arcs {
        let [start, end] = [start, end].map(|share| f64::from(share).mul_add(360.0, -90.0));
        let (sine, cosine) = start.to_radians().sin_cos();
        path.moveToPoint(NSPoint::new(
            radius.mul_add(cosine, centre.x),
            radius.mul_add(sine, centre.y),
        ));
        path.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle(
            centre, radius, start, end,
        );
    }
    path
}

#[cfg(test)]
mod tests {
    use std::ptr::null_mut;
    use std::time::Duration;

    use gpui::{Bounds, hsla, point, px, size};
    use objc2_core_graphics::{
        CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGDataProvider, CGImage,
        CGImageAlphaInfo,
    };

    use super::*;

    const WINDOW: f32 = 60.0;
    const TURN: GlyphMotion = GlyphMotion::Turning {
        period: Duration::from_secs(1),
    };
    const QUARTER: GlyphStroke = GlyphStroke {
        arcs: &[(0.0, 0.25)],
        radius: 0.4,
        width: 0.2,
    };

    fn square(x: f32, y: f32, side: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(side), px(side)))
    }

    /// How dark each point is, by its place from the window's top left.
    fn drawn(glyph: PlacedGlyph) -> impl Fn(usize, usize) -> u8 {
        drawn_after(&[], glyph)
    }

    /// Shown first in windows as tall as `earlier`.
    fn drawn_after(earlier: &[f32], placed: PlacedGlyph) -> impl Fn(usize, usize) -> u8 {
        let glyph = CompositedGlyph::outside(TURN);
        let window = CALayer::layer();
        window.setFrame(native_rect(square(0.0, 0.0, WINDOW)));
        glyph.clip.setGeometryFlipped(true);
        window.addSublayer(&glyph.clip);
        for &height in earlier.iter().chain(&[WINDOW]) {
            glyph.follow(Shown {
                glyph: placed,
                window_height: px(height),
                scale: 1.0,
            });
        }
        let side = WINDOW as usize;
        let space = CGColorSpace::new_device_rgb().unwrap();
        let alpha = CGImageAlphaInfo::PremultipliedLast.0;
        let canvas =
            // SAFETY: a null buffer has Core Graphics own one of the size it is told.
            unsafe { CGBitmapContextCreate(null_mut(), side, side, 8, 0, Some(&space), alpha) }
                .unwrap();
        window.renderInContext(&canvas);
        let image = CGBitmapContextCreateImage(Some(&canvas));
        let row = CGImage::bytes_per_row(image.as_deref());
        let provider = CGImage::data_provider(image.as_deref());
        let pixels = CGDataProvider::data(provider.as_deref()).unwrap().to_vec();
        move |x, y| pixels[y * row + x * 4 + 3]
    }

    #[test]
    fn an_arc_is_drawn_clockwise_from_the_top_where_the_window_has_it() {
        let placed = PlacedGlyph {
            stroke: QUARTER,
            bounds: square(10.0, 20.0, 20.0),
            clip: square(0.0, 0.0, WINDOW),
            color: hsla(0.0, 0.0, 0.0, 1.0),
        };
        let opacity = drawn(placed);
        assert!(
            opacity(25, 24) > 200,
            "the arc's middle, up and to the right"
        );
        assert_eq!([opacity(14, 24), opacity(14, 35), opacity(25, 35)], [0; 3]);
        assert_eq!([opacity(25, 44), opacity(45, 24)], [0; 2]);
    }

    #[test]
    fn a_fading_glyph_pulses_there_and_back_within_its_period_slowing_at_both_ends() {
        let fading = animation(GlyphMotion::Fading {
            period: Duration::from_secs(2),
            faintest: 0.4,
        });
        assert_eq!(fading.duration(), 1.0);
        assert!(fading.autoreverses());
        assert!(fading.timingFunction().is_some());
        assert_eq!(fading.keyPath().unwrap().to_string(), "opacity");
        let ends = [fading.fromValue(), fading.toValue()]
            .map(|end| end.unwrap().downcast::<NSNumber>().unwrap().as_f32());
        assert_eq!(ends, [1.0, 0.4]);
    }

    #[test]
    fn a_glyph_half_out_of_its_list_is_cut_off_at_the_edge() {
        let placed = PlacedGlyph {
            stroke: QUARTER,
            bounds: square(10.0, 20.0, 20.0),
            clip: Bounds::new(point(px(0.0), px(26.0)), size(px(WINDOW), px(20.0))),
            color: hsla(0.0, 0.0, 0.0, 1.0),
        };
        let opacity = drawn(placed);
        assert_eq!(opacity(25, 24), 0);
        assert!(opacity(28, 28) > 200);
    }

    #[test]
    fn a_glyph_stays_where_it_is_from_the_top_as_the_window_grows_taller() {
        let placed = PlacedGlyph {
            stroke: QUARTER,
            bounds: square(10.0, 20.0, 20.0),
            clip: square(0.0, 0.0, WINDOW),
            color: hsla(0.0, 0.0, 0.0, 1.0),
        };
        assert!(drawn_after(&[WINDOW - 20.0], placed)(25, 24) > 200);
    }
}
