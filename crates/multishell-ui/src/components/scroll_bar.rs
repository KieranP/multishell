//! The thumb over a scrolled view's edge, as a system overlay scroller draws
//! it; GPUI draws none. See docs/design/appearance/window-chrome.md.

use std::time::Duration;

use gpui::{
    App, Axis, Bounds, Context, CursorStyle, DispatchPhase, Div, Entity, Hitbox, HitboxBehavior,
    Hsla, IntoElement, ListOffset, ListState, MouseButton, MouseDownEvent, MouseExitEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollHandle, Task, UniformListScrollHandle,
    Window, canvas, div, fill, point, prelude::*, px, size,
};

/// The strip along the edge the thumb runs in.
const TRACK_THICKNESS: f32 = 12.0;
const THUMB_THICKNESS: f32 = 6.0;
const WIDENED_THUMB_THICKNESS: f32 = 8.0;
const EDGE_INSET: f32 = 2.0;
const SHORTEST_THUMB: f32 = 24.0;
const THUMB_OPACITY: f32 = 0.55;
const WIDENED_THUMB_OPACITY: f32 = 0.85;
const SHOWN_AFTER_SCROLL: Duration = Duration::from_secs(1);

/// How far a view is scrolled along one axis, and how far it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollExtent {
    pub offset: f32,
    pub furthest: f32,
}

/// What a bar reads and moves.
pub trait Scrollable: Clone + 'static {
    fn extent(&self, cx: &App) -> ScrollExtent;
    fn scroll_to(&self, offset: f32, cx: &mut App);
    /// The thumb was taken hold of or let go.
    fn set_held(&self, _is_held: bool) {}
    fn is_length_unknown(&self) -> bool {
        false
    }
    fn estimate_length(&self) {}
}

impl Scrollable for ScrollHandle {
    fn extent(&self, _: &App) -> ScrollExtent {
        ScrollExtent {
            offset: -f32::from(self.offset().y),
            furthest: f32::from(self.max_offset().y),
        }
    }

    fn scroll_to(&self, offset: f32, _: &mut App) {
        self.set_offset(point(self.offset().x, px(-offset)));
    }
}

/// A view scrolled sideways, its handle alone standing for the height.
#[derive(Clone)]
pub struct SidewaysView(pub ScrollHandle);

impl Scrollable for SidewaysView {
    fn extent(&self, _: &App) -> ScrollExtent {
        ScrollExtent {
            offset: -f32::from(self.0.offset().x),
            furthest: f32::from(self.0.max_offset().x),
        }
    }

    fn scroll_to(&self, offset: f32, _: &mut App) {
        self.0.set_offset(point(px(-offset), self.0.offset().y));
    }
}

impl Scrollable for UniformListScrollHandle {
    fn extent(&self, cx: &App) -> ScrollExtent {
        self.0.borrow().base_handle.extent(cx)
    }

    fn scroll_to(&self, offset: f32, cx: &mut App) {
        let handle = self.0.borrow().base_handle.clone();
        Scrollable::scroll_to(&handle, offset, cx);
    }
}

/// A list that measures an item only as it is drawn. The rest count as
/// `row_height` tall, or the thumb would be that of the few drawn so far.
#[derive(Clone)]
pub struct MeasuredList {
    pub list: ListState,
    pub row_height: f32,
}

impl Scrollable for MeasuredList {
    fn extent(&self, _: &App) -> ScrollExtent {
        ScrollExtent {
            offset: -f32::from(self.list.scroll_px_offset_for_scrollbar().y),
            furthest: f32::from(self.list.max_offset_for_scrollbar().y),
        }
    }

    fn scroll_to(&self, offset: f32, cx: &mut App) {
        if offset < self.extent(cx).furthest {
            self.list
                .set_offset_from_scrollbar(point(px(0.0), px(-offset)));
        } else {
            // The end by its item, as the heights on the way may be estimates.
            self.list.scroll_to(ListOffset {
                item_ix: self.list.item_count(),
                offset_in_item: px(0.0),
            });
        }
    }

    // Rows measured on the way would otherwise move the thumb from the pointer.
    fn set_held(&self, is_held: bool) {
        if is_held {
            self.list.scrollbar_drag_started();
        } else {
            self.list.scrollbar_drag_ended();
        }
    }

    // GPUI answers `None` for a list that overflows only where a height is
    // unknown, and forgets them all on a new width, an estimate with them.
    fn is_length_unknown(&self) -> bool {
        self.list.is_scrolled_to_end().is_none() && self.list.max_offset_for_scrollbar().y > px(0.0)
    }

    fn estimate_length(&self) {
        let _same_list = self
            .list
            .clone()
            .with_uniform_item_height(px(self.row_height));
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Thumb {
    start: f32,
    length: f32,
}

/// The thumb in a track as long as the view; `None` where all of it shows.
fn thumb_in(track: f32, extent: ScrollExtent) -> Option<Thumb> {
    if extent.furthest < 1.0 || track <= SHORTEST_THUMB {
        return None;
    }
    let length = (track * track / (track + extent.furthest)).max(SHORTEST_THUMB);
    let share = (extent.offset / extent.furthest).clamp(0.0, 1.0);
    Some(Thumb {
        start: (track - length) * share,
        length,
    })
}

/// The offset that puts the thumb's start at `start`.
fn offset_for(start: f32, thumb: Thumb, track: f32, furthest: f32) -> f32 {
    let travel = (track - thumb.length).max(1.0);
    (start / travel).clamp(0.0, 1.0) * furthest
}

#[derive(Default)]
struct ScrollBarState {
    last_offset: Option<f32>,
    was_just_scrolled: bool,
    is_pointer_over: bool,
    /// How far down the thumb the pointer took hold of it.
    grabbed_at: Option<f32>,
    hiding: Option<Task<()>>,
}

impl ScrollBarState {
    fn is_widened(&self) -> bool {
        self.is_pointer_over || self.grabbed_at.is_some()
    }

    fn is_shown(&self, hides_itself: bool) -> bool {
        !hides_itself || self.was_just_scrolled || self.is_widened()
    }

    fn note_offset(&mut self, offset: f32, cx: &mut Context<ScrollBarState>) {
        let last = self.last_offset.replace(offset);
        if last.is_some_and(|last| (last - offset).abs() >= 1.0) {
            self.show_for_a_while(cx);
        }
    }

    fn show_for_a_while(&mut self, cx: &mut Context<ScrollBarState>) {
        self.was_just_scrolled = true;
        self.hiding = Some(cx.spawn(async move |bar, cx| {
            cx.background_executor().timer(SHOWN_AFTER_SCROLL).await;
            let _gone = bar.update(cx, |bar, cx| {
                bar.was_just_scrolled = false;
                cx.notify();
            });
        }));
    }

    fn set_pointer_over(&mut self, is_over: bool, cx: &mut Context<ScrollBarState>) {
        if self.is_pointer_over != is_over {
            self.is_pointer_over = is_over;
            self.show_for_a_while(cx);
            cx.notify();
        }
    }
}

struct DrawnThumb {
    track: Bounds<Pixels>,
    thumb: Thumb,
    furthest: f32,
    hitbox: Hitbox,
}

/// Over the far edge of its parent, which is as large as the scrolled view and
/// draws this after it, the view's place being known only once laid out.
pub fn scroll_bar<S: Scrollable>(
    id: &'static str,
    axis: Axis,
    scrolled: S,
    color: Hsla,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<S> {
    let edge = match axis {
        Axis::Vertical => right_edge(),
        // Short of the corner, where the upright one ends.
        Axis::Horizontal => foot().right(px(TRACK_THICKNESS)),
    };
    bar_in(edge, id, axis, scrolled, color, window, cx)
}

/// The whole of the foot, for a view with no upright bar to end short of.
pub fn lone_sideways_scroll_bar(
    id: &'static str,
    scrolled: SidewaysView,
    color: Hsla,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let edge = foot().right_0();
    bar_in(edge, id, Axis::Horizontal, scrolled, color, window, cx)
}

fn right_edge() -> Div {
    div().top_0().bottom_0().right_0().w(px(TRACK_THICKNESS))
}

fn foot() -> Div {
    div().left_0().bottom_0().h(px(TRACK_THICKNESS))
}

fn bar_in<S: Scrollable>(
    edge: Div,
    id: &'static str,
    axis: Axis,
    scrolled: S,
    color: Hsla,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<S> {
    let state = window.use_keyed_state(id, cx, |_, _| ScrollBarState::default());
    let (measured, measured_state) = (scrolled.clone(), state.clone());
    let bar = canvas(
        move |track, window, cx| {
            if measured.is_length_unknown() {
                estimate_after_this_frame(&measured, &measured_state, cx);
            }
            let extent = measured.extent(cx);
            let thumb = thumb_in(along(track.size.into(), axis), extent);
            let is_shown = measured_state.update(cx, |bar, cx| {
                bar.note_offset(extent.offset, cx);
                if thumb.is_none() && bar.grabbed_at.take().is_some() {
                    measured.set_held(false);
                }
                bar.is_shown(cx.should_auto_hide_scrollbars())
            });
            let thumb = thumb.filter(|_| is_shown)?;
            let hitbox = window.insert_hitbox(
                strip(track, thumb, axis),
                HitboxBehavior::BlockMouseExceptScroll,
            );
            Some(DrawnThumb {
                track,
                thumb,
                furthest: extent.furthest,
                hitbox,
            })
        },
        move |_, drawn, window, cx| {
            if let Some(drawn) = drawn {
                paint_thumb(&drawn, axis, color, state.read(cx).is_widened(), window);
                follow_pointer(drawn, axis, scrolled, state, window);
            }
        },
    )
    .size_full();
    edge.absolute().debug_selector(|| id.to_owned()).child(bar)
}

/// A scrolled view filling what its column leaves, `bar` over its edge.
pub fn under_scroll_bar(view: impl IntoElement, bar: Option<impl IntoElement>) -> Div {
    fitted_under_scroll_bar(view, bar).flex_1()
}

/// As `under_scroll_bar`, no taller than the view needs.
pub(super) fn fitted_under_scroll_bar(
    view: impl IntoElement,
    bar: Option<impl IntoElement>,
) -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .min_h_0()
        .child(view)
        .children(bar)
}

/// Not in this frame, whose measured rows are still to be painted and hit.
fn estimate_after_this_frame<S: Scrollable>(
    scrolled: &S,
    state: &Entity<ScrollBarState>,
    cx: &mut App,
) {
    let (scrolled, state) = (scrolled.clone(), state.clone());
    cx.defer(move |cx| {
        scrolled.estimate_length();
        state.update(cx, |bar, cx| {
            // The offset the estimate moves is no scroll.
            bar.last_offset = None;
            cx.notify();
        });
    });
}

fn along(place: Point<Pixels>, axis: Axis) -> f32 {
    f32::from(match axis {
        Axis::Vertical => place.y,
        Axis::Horizontal => place.x,
    })
}

/// The thumb's length of the track, as thick as the track.
fn strip(track: Bounds<Pixels>, thumb: Thumb, axis: Axis) -> Bounds<Pixels> {
    let (start, length) = (px(thumb.start), px(thumb.length));
    match axis {
        Axis::Vertical => Bounds::new(
            track.origin + point(px(0.0), start),
            size(track.size.width, length),
        ),
        Axis::Horizontal => Bounds::new(
            track.origin + point(start, px(0.0)),
            size(length, track.size.height),
        ),
    }
}

fn paint_thumb(drawn: &DrawnThumb, axis: Axis, color: Hsla, is_widened: bool, window: &mut Window) {
    let (thickness, opacity) = if is_widened {
        (WIDENED_THUMB_THICKNESS, WIDENED_THUMB_OPACITY)
    } else {
        (THUMB_THICKNESS, THUMB_OPACITY)
    };
    let strip = drawn.hitbox.bounds;
    let (inset, thickness) = (px(EDGE_INSET), px(thickness));
    let pill = match axis {
        Axis::Vertical => Bounds::new(
            point(strip.right() - inset - thickness, strip.top() + inset),
            size(thickness, strip.size.height - inset * 2.0),
        ),
        Axis::Horizontal => Bounds::new(
            point(strip.left() + inset, strip.bottom() - inset - thickness),
            size(strip.size.width - inset * 2.0, thickness),
        ),
    };
    window.set_cursor_style(CursorStyle::Arrow, &drawn.hitbox);
    window.paint_quad(fill(pill, color.opacity(opacity)).corner_radii(thickness / 2.0));
}

fn follow_pointer<S: Scrollable>(
    drawn: DrawnThumb,
    axis: Axis,
    scrolled: S,
    state: Entity<ScrollBarState>,
    window: &mut Window,
) {
    let DrawnThumb {
        track,
        thumb,
        furthest,
        hitbox,
    } = drawn;
    let in_track = move |place: Point<Pixels>| along(place - track.origin, axis);
    let (bar, pressed, pressed_hitbox) = (state.clone(), scrolled.clone(), hitbox.clone());
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble
            && event.button == MouseButton::Left
            && pressed_hitbox.is_hovered(window)
        {
            pressed.set_held(true);
            bar.update(cx, |bar, cx| {
                bar.grabbed_at = Some(in_track(event.position) - thumb.start);
                cx.notify();
            });
            cx.stop_propagation();
        }
    });
    let (bar, dragged) = (state.clone(), scrolled.clone());
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        let is_over = hitbox.is_hovered(window);
        let Some(grabbed_at) = bar.read(cx).grabbed_at else {
            return bar.update(cx, |bar, cx| bar.set_pointer_over(is_over, cx));
        };
        if event.pressed_button == Some(MouseButton::Left) {
            let start = in_track(event.position) - grabbed_at;
            let track = along(track.size.into(), axis);
            dragged.scroll_to(offset_for(start, thumb, track, furthest), cx);
            bar.update(cx, |_, cx| cx.notify());
            cx.stop_propagation();
        } else {
            let_go(&bar, &dragged, cx);
        }
    });
    let bar = state.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble
            && event.button == MouseButton::Left
            && bar.read(cx).grabbed_at.is_some()
        {
            let_go(&bar, &scrolled, cx);
            cx.stop_propagation();
        }
    });
    window.on_mouse_event(move |_: &MouseExitEvent, _, _, cx| {
        state.update(cx, |bar, cx| bar.set_pointer_over(false, cx));
    });
}

fn let_go<S: Scrollable>(bar: &Entity<ScrollBarState>, scrolled: &S, cx: &mut App) {
    scrolled.set_held(false);
    bar.update(cx, |bar, cx| {
        bar.grabbed_at = None;
        bar.show_for_a_while(cx);
        cx.notify();
    });
}

/// Takes the middle of the thumb `id` draws at its start and drags it `by`.
#[cfg(any(test, feature = "test-support"))]
#[expect(clippy::expect_used, reason = "only tests call it")]
pub fn drag_thumb_for_test(id: &'static str, by: f32, cx: &mut gpui::VisualTestContext) {
    let track = cx.debug_bounds(id).expect("no such bar is drawn");
    let into_thumb = px(SHORTEST_THUMB / 2.0);
    let (at, by) = if track.size.width > track.size.height {
        let at = point(track.left() + into_thumb, track.center().y);
        (at, point(px(by), px(0.0)))
    } else {
        let at = point(track.center().x, track.top() + into_thumb);
        (at, point(px(0.0), px(by)))
    };
    let held = gpui::Modifiers::none();
    cx.simulate_mouse_move(at, None, held);
    cx.simulate_mouse_down(at, MouseButton::Left, held);
    let to = at + by;
    cx.simulate_mouse_move(to, MouseButton::Left, held);
    cx.simulate_mouse_up(to, MouseButton::Left, held);
    cx.run_until_parked();
}

/// Whether the bar `id` has a thumb in the last frame.
#[cfg(any(test, feature = "test-support"))]
pub fn is_thumb_drawn_for_test(id: &'static str, cx: &mut gpui::VisualTestContext) -> bool {
    let Some(track) = cx.debug_bounds(id) else {
        return false;
    };
    cx.update(|window, _| {
        let track = track.scale(window.scale_factor());
        let thickness = |size: gpui::Size<gpui::ScaledPixels>| size.width.min(size.height);
        window.painted_quads().iter().any(|quad| {
            track.contains(&quad.bounds.center())
                && thickness(quad.bounds.size) < thickness(track.size)
        })
    })
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, uniform_list};

    use super::*;

    const ROW: f32 = 20.0;
    const VIEW: f32 = 200.0;
    const BAR: &str = "test-scroll-bar";

    fn extent(offset: f32, furthest: f32) -> ScrollExtent {
        ScrollExtent { offset, furthest }
    }

    #[test]
    fn the_thumb_is_the_share_in_view_at_the_share_scrolled() {
        let thumb = thumb_in(200.0, extent(100.0, 200.0)).unwrap();
        assert_eq!((thumb.start, thumb.length), (50.0, 100.0));
        let at_the_end = thumb_in(200.0, extent(250.0, 200.0)).unwrap();
        assert_eq!(at_the_end.start + at_the_end.length, 200.0);
    }

    #[test]
    fn a_long_views_thumb_stays_long_enough_to_take_hold_of() {
        let thumb = thumb_in(200.0, extent(100_000.0, 100_000.0)).unwrap();
        assert_eq!(thumb.length, SHORTEST_THUMB);
        assert_eq!(thumb.start + thumb.length, 200.0);
    }

    #[test]
    fn a_view_showing_all_it_holds_has_no_thumb() {
        assert_eq!(thumb_in(200.0, extent(0.0, 0.0)), None);
        assert_eq!(thumb_in(0.0, extent(0.0, 500.0)), None);
    }

    #[test]
    fn a_thumb_dragged_to_where_it_is_drawn_leaves_the_offset_as_it_was() {
        for offset in [0.0, 120.0, 900.0] {
            let thumb = thumb_in(200.0, extent(offset, 900.0)).unwrap();
            let found = offset_for(thumb.start, thumb, 200.0, 900.0);
            assert!((found - offset).abs() < 0.1, "{found} for {offset}");
        }
        let thumb = thumb_in(200.0, extent(0.0, 900.0)).unwrap();
        assert_eq!(offset_for(-50.0, thumb, 200.0, 900.0), 0.0);
        assert_eq!(offset_for(500.0, thumb, 200.0, 900.0), 900.0);
    }

    #[gpui::test]
    fn a_bar_that_hides_itself_shows_for_a_second_after_a_scroll(cx: &mut TestAppContext) {
        let bar = cx.new(|_| ScrollBarState::default());
        let is_shown_at = |offset: f32, cx: &mut TestAppContext| {
            bar.update(cx, |bar, cx| {
                bar.note_offset(offset, cx);
                bar.is_shown(true)
            })
        };

        assert!(!is_shown_at(40.0, cx));
        assert!(is_shown_at(60.0, cx));
        cx.executor().advance_clock(SHOWN_AFTER_SCROLL * 2);
        cx.run_until_parked();

        assert!(!is_shown_at(60.0, cx));
        assert!(bar.read_with(cx, |bar, _| bar.is_shown(false)));
    }

    struct Rows {
        list: UniformListScrollHandle,
        presses: usize,
    }

    impl Render for Rows {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let rows = uniform_list("rows", 100, |range, _, _| {
                range.map(|_| div().h(px(ROW))).collect::<Vec<_>>()
            })
            .track_scroll(&self.list)
            .size_full();
            let bar = scroll_bar(
                BAR,
                Axis::Vertical,
                self.list.clone(),
                gpui::black(),
                window,
                cx,
            );
            div()
                .id("rows-area")
                .relative()
                .w_full()
                .h(px(VIEW))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|rows, _, _, _| rows.presses += 1),
                )
                .child(rows)
                .child(bar)
        }
    }

    #[gpui::test]
    fn dragging_the_thumb_scrolls_the_rows_to_their_end_and_presses_none(cx: &mut TestAppContext) {
        let (rows, cx) = cx.add_window_view(|_, _| Rows {
            list: UniformListScrollHandle::new(),
            presses: 0,
        });
        cx.run_until_parked();

        drag_thumb_for_test(BAR, VIEW, cx);

        rows.read_with(cx, |rows, cx| {
            assert_eq!(rows.list.extent(cx).offset, 100.0 * ROW - VIEW);
            assert_eq!(rows.presses, 0);
        });
    }
}
