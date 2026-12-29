//! A band of a view that keeps its last drawing while what it is drawn from is the same, so
//! that a view drawn often, for one child of it, does not draw its other parts anew.

use gpui::{
    AnyElement, AppContext, Context, Entity, IntoElement, Pixels, Render, StyleRefinement,
    WeakEntity, Window, div, prelude::*,
};

type Draw<Owner, Values> = fn(&mut Owner, &Values, &mut Window, &mut Context<Owner>) -> AnyElement;

struct Drawing<Owner, Values> {
    owner: WeakEntity<Owner>,
    values: Values,
    draw: Draw<Owner, Values>,
}

impl<Owner: 'static, Values: 'static> Render for Drawing<Owner, Values> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(any(test, feature = "test-support"))]
        {
            cx.default_global::<BandsDrawn>().0 += 1;
        }
        let Drawing {
            owner,
            values,
            draw,
        } = self;
        let drawn = owner.update(cx, |owner, cx| draw(owner, values, window, cx));
        div().size_full().children(drawn.ok())
    }
}

#[cfg(any(test, feature = "test-support"))]
#[derive(Default)]
struct BandsDrawn(usize);

#[cfg(any(test, feature = "test-support"))]
impl gpui::Global for BandsDrawn {}

/// How many times a band has been drawn, one that kept its drawing not counted.
#[cfg(any(test, feature = "test-support"))]
pub fn bands_drawn_for_test(cx: &gpui::App) -> usize {
    cx.try_global::<BandsDrawn>().map_or(0, |drawn| drawn.0)
}

/// Held by the view the band is part of.
pub struct KeptDrawing<Owner, Values>(Option<Entity<Drawing<Owner, Values>>>);

impl<Owner, Values> Default for KeptDrawing<Owner, Values> {
    fn default() -> Self {
        KeptDrawing(None)
    }
}

impl<Owner: 'static, Values: PartialEq + 'static> KeptDrawing<Owner, Values> {
    /// As wide as its place. `values` holds all that `draw` reads and that can change, but
    /// while `is_at_rest` is false, when the band is drawn each time.
    pub fn band(
        &mut self,
        height: Pixels,
        values: Values,
        is_at_rest: bool,
        draw: Draw<Owner, Values>,
        window: &Window,
        cx: &mut Context<Owner>,
    ) -> AnyElement {
        let owner = cx.weak_entity();
        let (drawing, is_same) = match &self.0 {
            Some(drawing) => {
                let is_same = drawing.read(cx).values == values;
                if !is_same {
                    drawing.update(cx, |drawing, _| drawing.values = values);
                }
                (drawing.clone(), is_same)
            }
            None => {
                let drawing = cx.new(|_| Drawing {
                    owner,
                    values,
                    draw,
                });
                self.0 = Some(drawing.clone());
                (drawing, false)
            }
        };
        // GPUI leaves a cached view's nodes out of the tree a screen reader is read.
        if is_same && is_at_rest && !window.is_a11y_active() {
            let place = StyleRefinement::default().w_full().flex_none().h(height);
            return drawing.cached(place).into_any_element();
        }
        div()
            .w_full()
            .flex_none()
            .h(height)
            .child(drawing)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Empty, TestAppContext, VisualTestContext, px};

    use super::*;

    #[derive(Default)]
    struct Owner {
        value: usize,
        is_moving: bool,
        drawn: Vec<usize>,
        band: KeptDrawing<Owner, usize>,
    }

    impl Render for Owner {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let (value, is_at_rest) = (self.value, !self.is_moving);
            let draw: Draw<Owner, usize> = |owner, value, _, _| {
                owner.drawn.push(*value);
                Empty.into_any_element()
            };
            self.band
                .band(px(20.0), value, is_at_rest, draw, window, cx)
        }
    }

    struct Drawn {
        owner: Entity<Owner>,
        cx: VisualTestContext,
    }

    impl Drawn {
        fn new(cx: &mut TestAppContext) -> Drawn {
            let (owner, cx) = cx.add_window_view(|_, _| Owner::default());
            let mut drawn = Drawn {
                owner,
                cx: cx.clone(),
            };
            drawn.after(|_| {});
            drawn.after(|_| {});
            drawn
        }

        /// What the band was drawn from in the draw that follows `change`.
        fn after(&mut self, change: impl FnOnce(&mut Owner)) -> Vec<usize> {
            self.owner.update(&mut self.cx, |owner, cx| {
                owner.drawn.clear();
                change(owner);
                cx.notify();
            });
            self.cx.run_until_parked();
            self.owner
                .read_with(&self.cx, |owner, _| owner.drawn.clone())
        }
    }

    #[gpui::test]
    fn a_band_is_not_drawn_again_as_its_view_is_until_a_value_changes(cx: &mut TestAppContext) {
        let mut drawn = Drawn::new(cx);

        assert!(drawn.after(|_| {}).is_empty());
        assert_eq!(drawn.after(|owner| owner.value = 1), [1]);
        drawn.after(|_| {});
        assert!(drawn.after(|_| {}).is_empty());
    }

    #[gpui::test]
    fn a_band_that_moves_is_drawn_each_time(cx: &mut TestAppContext) {
        let mut drawn = Drawn::new(cx);

        assert_eq!(drawn.after(|owner| owner.is_moving = true), [0]);
        assert_eq!(drawn.after(|_| {}), [0]);
        assert_eq!(drawn.after(|owner| owner.is_moving = false), [0]);
        assert!(drawn.after(|_| {}).is_empty());
    }
}
