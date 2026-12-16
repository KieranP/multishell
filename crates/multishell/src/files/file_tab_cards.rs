//! A file tab's review cards: each measured, the gap it needs opened under its
//! lines, and drawn over the list. See Docs/design/files/review-comments.md.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Context, Entity, Focusable, IntoElement, Pixels,
    Point, UniformListDecoration, Window, div, prelude::*, px, size,
};
use multishell_core::model::review_comment::DiffSide;
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::WorktreeId;

use super::diff_rows::FileRows;
use super::diff_view::{VERTICAL_INSET, row_height};
use super::file_font;
use super::file_tab::{FileTab, Shown, shows_split};
use super::review::{
    CARD_MARGIN, CARD_SIDE_MARGIN, CardKey, CardPlacement, HostsReviewCards, ReviewComposer, card,
    placements,
};
use super::row_gaps::RowGaps;
use super::scroll_place::{offset_for_row, top_row};

/// The cards as last laid out, and the gaps they opened.
#[derive(Default)]
pub(super) struct ShownCards {
    laid: Vec<LaidCard>,
    pub(super) gaps: RowGaps,
    /// The list's width they were measured at, 0 before it has one.
    measured_width: f32,
    reveals_composer: bool,
}

struct MeasuredCard {
    placement: CardPlacement,
    /// From the left, a split having two.
    column: usize,
    height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct LaidCard {
    card: CardKey,
    after_row: usize,
    column: usize,
    /// Below its gap's top.
    top: f32,
    height: f32,
}

/// Each column's cards stacked in the gap under their row, which is as tall as
/// the taller column's, so a split's rows stay level. What rounding up to whole
/// rows leaves over is shared above and below.
fn lay_out(measured: &[MeasuredCard], row_height: f32) -> (Vec<LaidCard>, RowGaps) {
    let mut ends: BTreeMap<usize, [f32; 2]> = BTreeMap::new();
    let mut laid = Vec::new();
    for card in measured {
        let after_row = card.placement.after_row;
        let ends = ends.entry(after_row).or_insert([CARD_MARGIN; 2]);
        let Some(end) = ends.get_mut(card.column) else {
            continue;
        };
        laid.push(LaidCard {
            card: card.placement.card,
            after_row,
            column: card.column,
            top: *end,
            height: card.height,
        });
        *end += card.height + CARD_MARGIN;
    }
    let slots_for = |[left, right]: [f32; 2]| (left.max(right) / row_height).ceil();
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

/// How far down to scroll so `span` shows, its top where it is the taller.
fn scroll_showing(span: Range<f32>, scrolled: f32, view_height: f32) -> f32 {
    span.start.min(scrolled.max(span.end - view_height))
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
        let row_height = row_height(file_font(cx).1);
        let width = f32::from(self.list.0.borrow().base_handle.bounds().size.width);
        let columns = match &rows.split {
            Some(split) if shows_split(rows, cx) => vec![
                (Some(DiffSide::Committed), &split.committed),
                (Some(DiffSide::OnDisk), &split.on_disk),
            ],
            _ => vec![(None, &rows.unified)],
        };
        let card_width = card_width(width, columns.len());
        let placed: Vec<(usize, CardPlacement)> = columns
            .into_iter()
            .enumerate()
            .flat_map(|(column, (side, drawn))| {
                let cards = self.cards_on(&self.path, side, cx);
                placements(&cards, drawn)
                    .into_iter()
                    .map(move |placement| (column, placement))
            })
            .collect();
        self.cards.measured_width = width;
        // Cards measured with no width would open tall gaps, only for the width to undo them.
        let measured: Vec<MeasuredCard> = if card_width > 0.0 {
            placed
                .into_iter()
                .filter_map(|(column, placement)| {
                    let mut element = card(self, placement.card, card_width, cx)?;
                    let room = size(
                        AvailableSpace::Definite(px(card_width)),
                        AvailableSpace::MinContent,
                    );
                    let height = f32::from(element.layout_as_root(room, window, cx).height).ceil();
                    Some(MeasuredCard {
                        placement,
                        column,
                        height,
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        let (laid, gaps) = lay_out(&measured, row_height);
        self.cards.laid = laid;
        self.part_rows(gaps, row_height);
        self.show_revealed_composer(row_height);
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

    /// A + on the last row in view opens its card below it.
    fn show_revealed_composer(&mut self, row_height: f32) {
        let height = f32::from(self.list.0.borrow().base_handle.bounds().size.height);
        let composer = self
            .cards
            .laid
            .iter()
            .find(|it| it.card == CardKey::Composer);
        let (true, Some(composer)) = (self.cards.reveals_composer, composer) else {
            return;
        };
        let top = self.top_of(composer, row_height);
        let span = top - CARD_MARGIN..top + composer.height + CARD_MARGIN;
        let scrolled = -self.scroll_offset_y();
        let shown = scroll_showing(span, scrolled, height - 2.0 * VERTICAL_INSET);
        self.cards.reveals_composer = false;
        if shown != scrolled {
            self.scroll_rows_to(-shown);
        }
    }

    /// A scope or a read that hides the composer would leave the keyboard in a
    /// field no longer drawn, the tab's own keys dead until a click.
    pub(super) fn take_keyboard_from_undrawn_composer(&self, window: &mut Window, cx: &mut App) {
        let is_drawn = match &self.shown {
            Shown::Text(_) if self.cards.measured_width > 0.0 => {
                let mut cards = self.cards.laid.iter();
                cards.any(|it| it.card == CardKey::Composer)
            }
            Shown::Text(_) | Shown::Nothing => return,
            Shown::Image(_) | Shown::Notice(_) => false,
        };
        let Some(composer) = self.composer.as_ref().filter(|_| !is_drawn) else {
            return;
        };
        if composer.has_keyboard(window, cx) {
            let tab = self.focus_handle(cx);
            window.defer(cx, move |window, cx| window.focus(&tab, cx));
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
        let column_count = match &self.shown {
            Shown::Text(rows) if shows_split(rows, cx) => 2,
            _ => 1,
        };
        let card_width = card_width(width, column_count);
        let column_width = width / column_count as f32;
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
                let left = laid.column as f32 * column_width + CARD_SIDE_MARGIN;
                let card = card(self, laid.card, card_width, cx)?;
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

fn card_width(width: f32, column_count: usize) -> f32 {
    width / column_count.max(1) as f32 - 2.0 * CARD_SIDE_MARGIN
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

    fn reveal_composer(&mut self) {
        self.cards.reveals_composer = true;
    }
}

#[cfg(test)]
pub(crate) mod tests;
