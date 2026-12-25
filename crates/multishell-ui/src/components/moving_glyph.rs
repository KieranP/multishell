//! A glyph that turns or fades by itself. The system's compositor moves it where it can, as
//! GPUI presents the whole window for each step. See docs/design/appearance/moving-glyphs.md.

use std::cell::OnceCell;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Easing, Element, ElementId, GlobalElementId, Hsla, InspectorElementId,
    IntoElement, LayoutId, Pixels, SharedString, Task, TimedTransformation, Transformation, Window,
    prelude::*, px, svg,
};
use multishell_platform::{
    CompositedGlyph, GlyphMotion, GlyphStroke, PlacedGlyph, is_capturing_window,
};

use super::window_cover::is_a_cover_up;

/// How often GPUI steps what moves by itself. It presents the whole window for each step, and
/// the highest rate in a window wins, so every `TimedTransformation` is given this one.
pub(super) const TIMED_MOTION_FRAMES_PER_SECOND: f32 = 30.0;
/// A layer is placed a frame before or after the window's own drawing, so one that is
/// scrolling is left to GPUI until it has been still this long.
const SETTLING: Duration = Duration::from_millis(200);

pub struct MovingGlyph {
    id: ElementId,
    drawing: AnyElement,
    color: Hsla,
    stroke: GlyphStroke,
    motion: GlyphMotion,
}

impl MovingGlyph {
    /// `drawing` is an svg of `stroke`, `side` across. `id` is unique among the glyphs of the
    /// nearest element with one of its own.
    pub fn new(
        id: impl Into<ElementId>,
        drawing: impl Into<SharedString>,
        stroke: GlyphStroke,
        motion: GlyphMotion,
        color: Hsla,
        side: f32,
    ) -> MovingGlyph {
        let drawing = svg()
            .path(drawing)
            .size(px(side))
            .text_color(color)
            .with_timed_transformation(timed(motion))
            .into_any_element();
        MovingGlyph {
            id: id.into(),
            drawing,
            color,
            stroke,
            motion,
        }
    }
}

fn timed(motion: GlyphMotion) -> TimedTransformation {
    match motion {
        GlyphMotion::Turning { period } => {
            TimedTransformation::rotation(period, Transformation::default())
        }
        GlyphMotion::Fading { period, faintest } => TimedTransformation::new(period)
            .to(Transformation::alpha(faintest))
            .with_alpha_easing(Easing::EaseInOut)
            .alternate(),
    }
    .with_max_fps(TIMED_MOTION_FRAMES_PER_SECOND)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DrawnBy {
    Compositor,
    /// Until what stands in the way of the compositor's has gone, which draws the window anew.
    Gpui,
    /// Until it has been still for a while, which nothing else would look at again.
    GpuiForNow,
}

fn drawn_by(is_gpuis: bool, is_gpuis_for_now: bool, still_for: Duration) -> DrawnBy {
    if is_gpuis {
        DrawnBy::Gpui
    } else if is_gpuis_for_now || still_for < SETTLING {
        DrawnBy::GpuiForNow
    } else {
        DrawnBy::Compositor
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Place {
    bounds: Bounds<Pixels>,
    /// What it is clipped to.
    clip: Bounds<Pixels>,
}

#[derive(Default)]
struct DrawnGlyph {
    /// `None` in it where the system moves nothing for the app.
    composited: OnceCell<Option<CompositedGlyph>>,
    last_moved: Option<(Place, Instant)>,
    settling: Option<Task<()>>,
}

impl DrawnGlyph {
    /// Whether the compositor has it, so GPUI is to draw nothing.
    fn hand_over(
        &mut self,
        glyph: &MovingGlyph,
        place: Place,
        window: &Window,
        cx: &mut App,
    ) -> bool {
        let still_for = self.still_for(place, cx.background_executor().now());
        let is_gpuis = cx.reduce_motion() || is_a_cover_up(cx);
        // A drag has its preview over the window, and its end redraws only the window it was in.
        let is_gpuis_for_now = is_capturing_window(cx) || cx.has_active_drag();
        match drawn_by(is_gpuis, is_gpuis_for_now, still_for) {
            DrawnBy::Gpui => self.settling = None,
            DrawnBy::GpuiForNow => self.look_again(window, cx),
            DrawnBy::Compositor => {
                self.settling = None;
                let composited = self
                    .composited
                    .get_or_init(|| CompositedGlyph::new(glyph.motion, window, cx));
                if let Some(composited) = composited {
                    let placed = PlacedGlyph {
                        stroke: glyph.stroke,
                        bounds: place.bounds,
                        clip: place.clip,
                        color: glyph.color,
                    };
                    composited.show(placed, window);
                }
                return composited.is_some();
            }
        }
        if let Some(Some(composited)) = self.composited.get() {
            composited.hide();
        }
        false
    }

    fn still_for(&mut self, place: Place, now: Instant) -> Duration {
        match self.last_moved {
            Some((last_place, since)) if last_place == place => now.duration_since(since),
            _ => {
                self.last_moved = Some((place, now));
                Duration::ZERO
            }
        }
    }

    fn look_again(&mut self, window: &Window, cx: &App) {
        let view = window.current_view();
        self.settling = Some(cx.spawn(async move |cx| {
            cx.background_executor().timer(SETTLING).await;
            cx.update(|cx| cx.notify(view));
        }));
    }
}

impl Element for MovingGlyph {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.drawing.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.drawing.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let place = Place {
            bounds,
            clip: window.content_mask().bounds,
        };
        let is_handed_over = id.is_some_and(|id| {
            window.with_element_state(id, |drawn: Option<DrawnGlyph>, window| {
                let mut drawn = drawn.unwrap_or_default();
                (drawn.hand_over(self, place, window, cx), drawn)
            })
        });
        if !is_handed_over {
            self.drawing.paint(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext, VisualTestContext, div, hsla};
    use multishell_platform::composited_glyphs_for_test;

    use super::*;
    use crate::components::window_cover::WindowCover;

    const SIDE: f32 = 10.0;

    struct Row {
        top: Rc<Cell<f32>>,
        is_covered: Rc<Cell<bool>>,
        shows_glyph: Rc<Cell<bool>>,
        draws: Rc<Cell<usize>>,
    }

    impl Render for Row {
        fn render(&mut self, _: &mut Window, _: &mut Context<Row>) -> impl IntoElement {
            self.draws.set(self.draws.get() + 1);
            let stroke = GlyphStroke {
                arcs: &[(0.0, 0.2)],
                radius: 0.4,
                width: 0.2,
            };
            let motion = GlyphMotion::Turning {
                period: Duration::from_secs(1),
            };
            let glyph = MovingGlyph::new(
                "glyph",
                "arc",
                stroke,
                motion,
                hsla(0.0, 0.0, 0.0, 1.0),
                SIDE,
            );
            let cover = div().id("sheet").child(WindowCover);
            div()
                .pt(px(self.top.get()))
                .children(self.shows_glyph.get().then_some(glyph))
                .children(self.is_covered.get().then_some(cover))
        }
    }

    struct Shown<'a> {
        top: Rc<Cell<f32>>,
        is_covered: Rc<Cell<bool>>,
        shows_glyph: Rc<Cell<bool>>,
        draws: Rc<Cell<usize>>,
        cx: &'a mut VisualTestContext,
    }

    impl Shown<'_> {
        fn new(cx: &mut TestAppContext) -> Shown<'_> {
            let top = Rc::new(Cell::new(0.0));
            let (is_covered, shows_glyph) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(true)));
            let draws = Rc::new(Cell::new(0));
            let row = Row {
                top: top.clone(),
                is_covered: is_covered.clone(),
                shows_glyph: shows_glyph.clone(),
                draws: draws.clone(),
            };
            let (_, cx) = cx.add_window_view(|_, _| row);
            Shown {
                top,
                is_covered,
                shows_glyph,
                draws,
                cx,
            }
        }

        fn draw(&mut self) {
            self.cx.update(|window, _| window.refresh());
            self.cx.run_until_parked();
        }

        fn wait(&mut self) {
            self.cx.executor().advance_clock(SETTLING);
            self.cx.run_until_parked();
        }

        /// A test's draw is inside GPUI's flush of effects, so what it drops waits for the next.
        fn release_dropped(&mut self) {
            self.cx.update(|_, _| {});
        }

        /// Where down the window the compositor has it.
        fn composited(&mut self) -> Option<f32> {
            let glyphs = self.cx.update(|_, cx| composited_glyphs_for_test(cx));
            assert!(glyphs.len() < 2);
            glyphs.first().map(|it| f32::from(it.bounds.top()))
        }
    }

    #[gpui::test]
    fn a_still_glyph_goes_to_the_compositor_and_the_window_is_drawn_no_more(
        cx: &mut TestAppContext,
    ) {
        let mut shown = Shown::new(cx);
        assert_eq!(shown.composited(), None);
        shown.wait();
        assert_eq!(shown.composited(), Some(0.0));
        let draws = shown.draws.get();
        shown.wait();
        shown.wait();
        assert_eq!(shown.draws.get(), draws);
    }

    #[gpui::test]
    fn a_glyph_that_moves_is_gpuis_until_it_has_been_still_for_a_while(cx: &mut TestAppContext) {
        let mut shown = Shown::new(cx);
        shown.wait();
        shown.top.set(30.0);
        shown.draw();
        assert_eq!(shown.composited(), None);
        shown.wait();
        assert_eq!(shown.composited(), Some(30.0));
    }

    #[gpui::test]
    fn a_frame_that_moves_nothing_does_not_end_a_slow_scroll(cx: &mut TestAppContext) {
        let mut shown = Shown::new(cx);
        shown.wait();
        shown.top.set(30.0);
        shown.draw();
        shown.draw();
        assert_eq!(shown.composited(), None);
        shown.wait();
        assert_eq!(shown.composited(), Some(30.0));
    }

    #[gpui::test]
    fn a_glyph_stays_the_compositors_as_the_window_is_drawn_for_something_else(
        cx: &mut TestAppContext,
    ) {
        let mut shown = Shown::new(cx);
        shown.wait();
        shown.draw();
        assert_eq!(shown.composited(), Some(0.0));
    }

    #[gpui::test]
    fn a_glyph_under_a_cover_is_gpuis_and_the_compositors_again_once_it_is_down(
        cx: &mut TestAppContext,
    ) {
        let mut shown = Shown::new(cx);
        shown.wait();
        shown.is_covered.set(true);
        shown.draw();
        assert_eq!(shown.composited(), None);
        shown.wait();
        assert_eq!(shown.composited(), None);
        shown.is_covered.set(false);
        shown.draw();
        shown.release_dropped();
        assert_eq!(shown.composited(), Some(0.0));
    }

    #[gpui::test]
    fn a_glyph_no_longer_drawn_leaves_the_compositor(cx: &mut TestAppContext) {
        let mut shown = Shown::new(cx);
        shown.wait();
        shown.shows_glyph.set(false);
        shown.draw();
        assert_eq!(shown.composited(), None);
    }

    #[gpui::test]
    fn no_glyph_goes_to_the_compositor_under_reduce_motion(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_reduce_motion(true));
        let mut shown = Shown::new(cx);
        shown.wait();
        shown.draw();
        assert_eq!(shown.composited(), None);
    }

    #[test]
    fn a_glyph_gpui_draws_for_a_picture_or_a_drag_is_looked_at_again() {
        assert_eq!(drawn_by(false, true, SETTLING), DrawnBy::GpuiForNow);
        assert_eq!(drawn_by(false, false, SETTLING), DrawnBy::Compositor);
    }
}
