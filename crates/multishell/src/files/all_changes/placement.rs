//! Where the All changes list puts an item it goes to: under the held header
//! and a few rows, or a third of the way down. See docs/design/files/all-changes-tab.md.

use gpui::{Context, ListOffset, px};
use multishell_ui::appearance::Appearance;

use super::super::all_changes_view::item_height;
use super::super::diff::change_steps::rows_above_a_change;
use super::super::diff_view::row_height;
use super::super::file_font;
use super::file_header::HEADER_HEIGHT;
use super::text_keys::offset_above;
use super::{AllChangesTab, Item};

/// Going to an item lays it out in the next frame, and a card above it may then
/// move it; one not settled after this many is let go, or the tab would draw for ever.
pub(super) const FRAMES_TO_SETTLE: u8 = 3;

/// A scroll moves by whole device pixels, so a place this near is reached.
const REACHED_WITHIN: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    UnderContextRows,
    ThirdOfTheWayDown,
}

/// An item the list was sent to, until a layout shows it there.
pub(super) struct AwaitedPlace {
    pub(super) item: usize,
    pub(super) place: Place,
    frames_left: u8,
}

impl AllChangesTab {
    fn distance_below_the_top(&self, place: Place, row_height: f32) -> f32 {
        match place {
            Place::UnderContextRows => {
                let rows = rows_above_a_change(self.height_under_the_header(), row_height);
                HEADER_HEIGHT + rows as f32 * row_height
            }
            Place::ThirdOfTheWayDown => f32::from(self.list.viewport_bounds().size.height) / 3.0,
        }
    }

    /// Cards' height is known only once they are laid out, so the list starts
    /// under any above `item`, which `settle_place` then moves by them.
    pub(super) fn go_to_item(&mut self, item: usize, place: Place, cx: &Context<AllChangesTab>) {
        self.note_scrolled();
        let row_height = row_height(file_font(cx).1);
        let metrics = cx.global::<Appearance>().metrics;
        let at_the_top = ListOffset {
            item_ix: item,
            offset_in_item: px(0.0),
        };
        let below = self.distance_below_the_top(place, row_height);
        let top = offset_above(at_the_top, below, |index| match self.items.get(index)? {
            Item::Cards { .. } => None,
            above => Some(item_height(above, row_height, metrics)),
        });
        self.list.scroll_to(top);
        self.awaited_place = Some(AwaitedPlace {
            item,
            place,
            frames_left: FRAMES_TO_SETTLE,
        });
    }

    /// After a layout, which knows every height.
    pub(in crate::files) fn settle_place(&mut self, cx: &mut Context<AllChangesTab>) {
        let Some(awaited) = self.awaited_place.take() else {
            return;
        };
        let below = self.distance_below_the_top(awaited.place, row_height(file_font(cx).1));
        let top = self.list.viewport_bounds().top() + px(below);
        let distance = self
            .list
            .bounds_for_item(awaited.item)
            .map(|bounds| f32::from(bounds.top() - top));
        let is_settled = distance.is_some_and(|distance| distance.abs() < REACHED_WITHIN);
        if is_settled || awaited.frames_left == 0 {
            return;
        }
        if let Some(distance) = distance {
            self.list.scroll_by(px(distance));
        }
        self.awaited_place = Some(AwaitedPlace {
            frames_left: awaited.frames_left - 1,
            ..awaited
        });
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
