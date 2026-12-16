//! A file tab's review cards: each measured, the gap it needs opened under its
//! lines, and drawn over the list. See Docs/design/files/review-comments.md.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Context, Entity, IntoElement, Pixels, Point,
    UniformListDecoration, Window, div, prelude::*, px, size,
};
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::WorktreeId;

use super::change_steps::rows_above_a_change;
use super::diff_rows::FileRows;
use super::diff_view::{VERTICAL_INSET, gutter_width, row_height};
use super::file_font;
use super::file_tab::{FileTab, Shown, shows_split};
use super::file_tab_selection::{column_rows, numbering};
use super::file_tab_view::measured_width;
use super::review::{
    CARD_MARGIN, CARD_SIDE_MARGIN, CardKey, HostsReviewCards, PlacedCard, ReviewComposer, card,
    scroll_showing, take_keyboard_from_composer,
};
use super::row_gaps::RowGaps;
use super::scroll_place::{offset_for_row, top_row};
use super::text_selection::SelectedColumn;

/// The cards as last laid out, and the gaps they opened.
#[derive(Default)]
pub(super) struct ShownCards {
    laid: Vec<LaidCard>,
    pub(super) gaps: RowGaps,
    /// The list's width they were measured at, 0 before it has one.
    measured_width: f32,
    /// Each column's gutter, which its cards stand clear of.
    gutter_widths: Vec<f32>,
    /// To come into view once laid out.
    revealed: Option<CardKey>,
}

struct MeasuredCard {
    placed: PlacedCard,
    height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct LaidCard {
    card: CardKey,
    first_row: usize,
    after_row: usize,
    column: usize,
    /// Below its gap's top.
    top: f32,
    height: f32,
}

/// Each column's cards stacked in the gap under their row, which is as tall as
/// the taller column's, so a split's rows stay level. A gap is whole rows: the
/// margins give up to half of theirs to save one, and share what is left over.
fn lay_out(measured: &[MeasuredCard], row_height: f32) -> (Vec<LaidCard>, RowGaps) {
    let mut ends: BTreeMap<usize, [f32; 2]> = BTreeMap::new();
    let mut laid = Vec::new();
    for MeasuredCard { placed, height } in measured {
        let (column, after_row) = (placed.column, placed.placement.after_row);
        let ends = ends.entry(after_row).or_insert([CARD_MARGIN; 2]);
        let Some(end) = ends.get_mut(column) else {
            continue;
        };
        laid.push(LaidCard {
            card: placed.placement.card,
            first_row: placed.placement.first_row,
            after_row,
            column,
            top: *end,
            height: *height,
        });
        *end += height + CARD_MARGIN;
    }
    let slots_for = |[left, right]: [f32; 2]| ((left.max(right) - CARD_MARGIN) / row_height).ceil();
    for card in &mut laid {
        if let Some(ends) = ends.get(&card.after_row) {
            let [left, right] = *ends;
            card.top += (slots_for(*ends) * row_height - left.max(right)) / 2.0;
        }
    }
    let gaps = ends
        .into_iter()
        .map(|(row, ends)| (row, slots_for(ends) as usize));
    (laid, RowGaps::new(gaps))
}

impl FileTab {
    /// Before the rows are drawn, the cards placed and measured again and the
    /// gaps set to them.
    pub(super) fn settle_cards(
        &mut self,
        rows: &FileRows,
        window: &mut Window,
        cx: &mut Context<FileTab>,
    ) {
        let (family, font_size) = file_font(cx);
        let row_height = row_height(font_size);
        let width = f32::from(self.list.0.borrow().base_handle.bounds().size.width);
        let is_split = shows_split(rows, cx);
        let digit_width = measured_width(window, &family, font_size, "0");
        let shown_columns = if is_split { 2 } else { 1 };
        self.cards.gutter_widths = (0..shown_columns)
            .map(|index| {
                let column = SelectedColumn::at(index, is_split);
                column_rows(rows, column).map_or(0.0, |drawn| {
                    gutter_width(drawn, numbering(column), digit_width, row_height)
                })
            })
            .collect();
        let placed = self.placed_cards(&self.path, rows, is_split, cx);
        self.cards.measured_width = width;
        // Cards measured with no width would open tall gaps, only for the width to undo them.
        let measured: Vec<MeasuredCard> = if width > 0.0 {
            placed
                .into_iter()
                .filter_map(|placed| {
                    let (_, card_width) = self.cards.across(placed.column, width);
                    let card = card(self, placed.placement.card, cx)?;
                    let mut element = card.w(px(card_width)).into_any_element();
                    let room = size(
                        AvailableSpace::Definite(px(card_width)),
                        AvailableSpace::MinContent,
                    );
                    let height = f32::from(element.layout_as_root(room, window, cx).height).ceil();
                    Some(MeasuredCard { placed, height })
                })
                .collect()
        } else {
            Vec::new()
        };
        let (laid, gaps) = lay_out(&measured, row_height);
        self.cards.laid = laid;
        self.part_rows(gaps, row_height);
        self.show_revealed_card(row_height);
    }

    /// Opens and closes gaps, the row at the top staying where it is.
    pub(super) fn part_rows(&mut self, gaps: RowGaps, row_height: f32) {
        if gaps == self.cards.gaps {
            return;
        }
        let before = std::mem::replace(&mut self.cards.gaps, gaps);
        let gaps = &self.cards.gaps;
        let top = top_row(self.scroll_offset_y(), row_height);
        let moved = before.carried_to(gaps, top);
        if moved != top {
            self.scroll_rows_to(offset_for_row(moved, row_height));
        }
        // A reveal not drawn yet names a slot, which the gaps have moved.
        if let Some(reveal) = &mut self.list.0.borrow_mut().deferred_scroll_to_item {
            reveal.item_index = gaps.slot_of(before.rows_before(reveal.item_index));
        }
    }

    fn scroll_offset_y(&self) -> f32 {
        f32::from(self.list.0.borrow().base_handle.offset().y)
    }

    /// A + on the last row in view opens its card below it, shown by the least
    /// scroll. A click on a Review row names a comment anywhere in the file, whose
    /// lines give way only to a card that would not fit under them.
    fn show_revealed_card(&mut self, row_height: f32) {
        let Some(revealed) = self.cards.revealed else {
            return;
        };
        let Some(card) = self.cards.laid.iter().find(|it| it.card == revealed) else {
            // One the rows do not show would scroll them as some later read places it.
            if self.cards.measured_width > 0.0 && !self.is_read_awaited() {
                self.cards.revealed = None;
            }
            return;
        };
        let height = f32::from(self.list.0.borrow().base_handle.bounds().size.height);
        let top = self.top_of(card, row_height);
        let span = top - CARD_MARGIN..top + card.height + CARD_MARGIN;
        let scrolled = -self.scroll_offset_y();
        let from = match card.card {
            CardKey::Comment(_) => self.offset_under_context_rows(card, height, row_height),
            CardKey::Composer => scrolled,
        };
        let shown = scroll_showing(span, from, height - 2.0 * VERTICAL_INSET);
        self.cards.revealed = None;
        if shown != scrolled {
            self.scroll_rows_to(-shown);
        }
    }

    /// What puts the first line a card quotes a few rows below the top.
    fn offset_under_context_rows(&self, card: &LaidCard, view_height: f32, row_height: f32) -> f32 {
        let slot = self.cards.gaps.slot_of(card.first_row);
        slot.saturating_sub(rows_above_a_change(view_height, row_height)) as f32 * row_height
    }

    pub(super) fn take_keyboard_from_undrawn_composer(&self, window: &mut Window, cx: &mut App) {
        let is_drawn = match &self.shown {
            Shown::Text(_) if self.shows_page(cx) => false,
            Shown::Text(_) if self.cards.measured_width > 0.0 => {
                let mut cards = self.cards.laid.iter();
                cards.any(|it| it.card == CardKey::Composer)
            }
            Shown::Text(_) | Shown::Nothing => return,
            Shown::Image(_) | Shown::Notice(_) => false,
        };
        if !is_drawn {
            take_keyboard_from_composer(self, window, cx);
        }
    }

    /// From the first row's top.
    fn top_of(&self, card: &LaidCard, row_height: f32) -> f32 {
        (self.cards.gaps.slot_of(card.after_row) + 1) as f32 * row_height + card.top
    }

    /// What draws the cards over the list, `None` with none to draw.
    pub(super) fn cards_over_rows(&self, cx: &Context<FileTab>) -> Option<CardsOverRows> {
        let has_cards = !self.cards.laid.is_empty()
            || (self.cards.measured_width <= 0.0 && self.has_cards_to_place(cx));
        has_cards.then(|| CardsOverRows { view: cx.entity() })
    }

    fn has_cards_to_place(&self, cx: &App) -> bool {
        !self.cards_on(&self.path, None, cx).is_empty()
    }

    fn drawn_cards(
        &mut self,
        visible: Range<usize>,
        width: f32,
        row_height: f32,
        cx: &mut Context<FileTab>,
    ) -> AnyElement {
        if width != self.cards.measured_width {
            let view = cx.entity();
            cx.defer(move |cx| view.update(cx, |_, cx| cx.notify()));
        }
        let in_view = visible.start as f32 * row_height..visible.end as f32 * row_height;
        let cards: Vec<AnyElement> = self
            .cards
            .laid
            .iter()
            .filter_map(|laid| {
                let top = self.top_of(laid, row_height);
                let is_in_view = top < in_view.end && top + laid.height > in_view.start;
                // The composer is drawn out of view too, or its field would lose the keyboard.
                if !is_in_view && laid.card != CardKey::Composer {
                    return None;
                }
                let (left, card_width) = self.cards.across(laid.column, width);
                let card = card(self, laid.card, cx)?.w(px(card_width));
                Some(
                    div()
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .child(card)
                        .into_any_element(),
                )
            })
            .collect();
        div()
            .relative()
            .size_full()
            .children(cards)
            .into_any_element()
    }
}

impl ShownCards {
    pub(super) fn forget_reveal(&mut self) {
        self.revealed = None;
    }

    /// Where a card in `column` starts and how wide it is, in a list `width` wide.
    fn across(&self, column: usize, width: f32) -> (f32, f32) {
        let column_width = width / self.gutter_widths.len().max(1) as f32;
        let gutter = self.gutter_widths.get(column).copied().unwrap_or_default();
        let left = column as f32 * column_width + gutter + CARD_SIDE_MARGIN;
        let card_width = column_width - gutter - 2.0 * CARD_SIDE_MARGIN;
        (left, card_width.max(0.0))
    }
}

/// Drawn by the list once it has scrolled, so a card moves with its row.
pub(super) struct CardsOverRows {
    view: Entity<FileTab>,
}

impl UniformListDecoration for CardsOverRows {
    fn compute(
        &self,
        visible_range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: Point<Pixels>,
        item_height: Pixels,
        _: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let (width, row_height) = (f32::from(bounds.size.width), f32::from(item_height));
        self.view
            .update(cx, |view, cx| {
                view.drawn_cards(visible_range, width, row_height, cx)
            })
            .into_any_element()
    }
}

impl HostsReviewCards for FileTab {
    fn review_worktree(&self) -> &WorktreeId {
        &self.worktree
    }

    fn composer(&self) -> Option<&ReviewComposer> {
        self.composer.as_ref()
    }

    fn composer_slot(&mut self) -> &mut Option<ReviewComposer> {
        &mut self.composer
    }

    fn rows_of(&self, path: &str) -> Option<Arc<FileRows>> {
        match &self.shown {
            Shown::Text(rows) if path == self.path => Some(rows.clone()),
            _ => None,
        }
    }

    fn scope_read(&self, cx: &App) -> ChangeScope {
        self.scope_of_read(cx)
    }

    fn reveal_card(&mut self, card: CardKey, _: &str) {
        self.cards.revealed = Some(card);
    }
}

#[cfg(test)]
pub(crate) mod tests;
