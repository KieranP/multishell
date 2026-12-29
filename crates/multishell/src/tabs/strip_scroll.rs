//! How far a strip has scrolled, and the glide that brings a tab into view.

use std::time::Instant;

use gpui::{App, Context, Pixels, Point, ScrollHandle, point, px};
use multishell_core::model::tabs::{GroupId, TabId};
use multishell_ui::components::kept_drawing::KeptDrawing;
use multishell_ui::motion::Glide;

use super::drawn_group::DrawnGroup;
use super::strip_content::StripContent;
use super::strip_layout::{StripEnd, StripFit};
use super::tab_area::TabArea;

/// One strip's scroller and its last drawing.
#[derive(Default)]
pub(super) struct StripScroll {
    pub(super) handle: ScrollHandle,
    /// The shown tab it last scrolled into view; `None` while every tab fits.
    revealed: Option<TabId>,
    pub(super) glide: Option<Glide>,
    pub(super) drawing: KeptDrawing<TabArea, StripContent>,
}

impl StripScroll {
    fn offset(&self) -> f32 {
        scrolled_across(&self.handle)
    }

    fn set_offset(&self, offset: f32) {
        self.handle.set_offset(point(px(-offset), px(0.0)));
    }

    fn glide_to(&mut self, offset: f32, now: Instant) {
        self.glide = Some(Glide::scrolling(self.offset(), offset, now));
    }

    fn follow_glide(&mut self, now: Instant) {
        if let Some(glide) = self.glide {
            self.set_offset(glide.at(now));
            self.glide = Some(glide).filter(|glide| !glide.is_over(now));
        }
    }
}

impl TabArea {
    /// A tab newly shown, from the keyboard or just opened, glides to the middle of a
    /// strip too full to show it; a strip only now too full has it there at once.
    pub(super) fn reveal_shown_tab(
        &mut self,
        group: &DrawnGroup,
        fit: StripFit,
        now: Instant,
        cx: &App,
    ) -> ScrollHandle {
        let scroll = self.strips.entry(group.id).or_default();
        if !fit.layout.scrolls {
            (scroll.revealed, scroll.glide) = (None, None);
            return scroll.handle.clone();
        }
        let index = group
            .tabs
            .iter()
            .position(|tab| group.shown == Some(tab.id()));
        if let Some(index) = index.filter(|_| scroll.revealed != group.shown) {
            let offset = fit.layout.offset_centring(index, fit.viewport, fit.count);
            if scroll.revealed.is_some() && !cx.reduce_motion() {
                scroll.glide_to(offset, now);
            } else {
                scroll.glide = None;
                scroll.set_offset(offset);
            }
            scroll.revealed = group.shown;
        }
        scroll.follow_glide(now);
        scroll.handle.clone()
    }

    /// Scrolls by the tab that end clips, else the next one past it.
    pub(super) fn scroll_past(
        &mut self,
        group: GroupId,
        end: StripEnd,
        fit: StripFit,
        cx: &mut Context<TabArea>,
    ) {
        let Some(strip) = self.strips.get_mut(&group) else {
            return;
        };
        let layout = fit.layout;
        let Some(index) = layout.step_target(end, strip.offset(), fit.viewport, fit.count) else {
            return;
        };
        let offset = layout.offset_revealing(index, end, fit.viewport, fit.count);
        if cx.reduce_motion() {
            strip.set_offset(offset);
        } else {
            strip.glide_to(offset, cx.background_executor().now());
        }
        cx.notify();
    }
}

/// GPUI counts it down from nothing.
fn scrolled_across(handle: &ScrollHandle) -> f32 {
    -f32::from(handle.offset().x)
}

/// How far the tabs have scrolled. A strip that fits does not track its
/// scroller, which keeps whatever offset it had when the strip last scrolled.
pub(super) fn travelled(scroll: &ScrollHandle, fit: StripFit) -> f32 {
    if fit.layout.scrolls {
        scrolled_across(scroll)
    } else {
        0.0
    }
}

/// What GPUI leaves out of a turn over a row that scrolls sideways alone: it
/// takes the sideways part of any turn that has one, however small.
pub(super) fn movement_left_out(turned: Point<Pixels>) -> Pixels {
    let is_mostly_vertical = turned.y.abs() > turned.x.abs();
    match is_mostly_vertical && turned.x != px(0.0) {
        true => turned.y - turned.x,
        false => px(0.0),
    }
}
