//! Review cards in the All changes tab: each file's placed against its own
//! rows, an item of the list under their row. See docs/design/files/review-comments.md.

use std::sync::Arc;

use gpui::{AnyElement, App, Context, IntoElement, ListOffset, Window, div, prelude::*, px};
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::WorktreeId;

use super::super::diff::change_steps::CONTEXT_ROWS_ABOVE_A_CHANGE;
use super::super::diff::diff_rows::FileRows;
use super::super::diff_view::{RowsLook, is_gap_within, side_by_side, stepped_box_past_cards};
use super::super::review::{
    CARD_MARGIN, CARD_SIDE_MARGIN, CardKey, HostsReviewCards, PlacedCard, ReviewComposer, card,
    follow_comments, scope_read_against, scroll_showing, take_keyboard_from_composer,
};
use super::file_header::HEADER_HEIGHT;
use super::placement::{FRAMES_TO_SETTLE, Place};
use super::{AllChangesTab, Content, Item, ItemKey};

/// A card to come into view once its file's rows place it.
pub(super) struct RevealedCard {
    card: CardKey,
    path: String,
    frames_left: u8,
}

/// Kept open either side of a commented line inside a fold.
const ROWS_HELD_AROUND_A_CARDS_LINES: usize = 2;

/// Whether `row` stays out of a fold for the card: one of its lines or near.
pub(super) fn holds_open(card: &PlacedCard, row: usize) -> bool {
    let first = card.placement.first_row;
    let last = card.placement.after_row + ROWS_HELD_AROUND_A_CARDS_LINES;
    (first.saturating_sub(ROWS_HELD_AROUND_A_CARDS_LINES)..=last).contains(&row)
}

impl AllChangesTab {
    pub(super) fn placed_cards_of(&self, file: usize, cx: &App) -> Vec<PlacedCard> {
        let (Some(changed), Some(rows)) = (self.files.get(file), self.file_rows(file)) else {
            return Vec::new();
        };
        let is_split = self.draws_split(rows);
        self.placed_cards(&changed.change.path, rows, is_split, cx)
    }

    /// After the items are built: the composer's among them, which the list
    /// keeps drawing off the screen while it has the keyboard.
    pub(super) fn note_composer_item(&mut self, cx: &App) {
        self.composer_item = self.item_holding(CardKey::Composer);
        if let (Some(item), Some(composer)) = (self.composer_item, &self.composer) {
            let field = composer.focus_handle(cx);
            self.list.splice_focusable(item..item + 1, [Some(field)]);
        }
    }

    fn item_holding(&self, card: CardKey) -> Option<usize> {
        self.items.iter().position(|item| {
            let Item::Cards { file, after_row } = item else {
                return false;
            };
            self.cards.get(*file).is_some_and(|cards| {
                let mut under_row = cards
                    .iter()
                    .filter(|it| it.placement.after_row == *after_row);
                under_row.any(|it| it.placement.card == card)
            })
        })
    }

    /// The first row a card quotes, or the fold hiding it.
    fn first_quoted_item(&self, card: CardKey) -> Option<usize> {
        let (file, quoting) = self.cards.iter().enumerate().find_map(|(file, cards)| {
            let quoting = cards.iter().find(|it| it.placement.card == card)?;
            Some((file, quoting))
        })?;
        let path = &self.files.get(file)?.change.path;
        let (item, _) = self.item_of(path, &ItemKey::Row(quoting.placement.first_row))?;
        Some(item)
    }

    /// Whether `path` is listed with rows held, or about to be, for a card to
    /// go under.
    pub(crate) fn shows_rows_of(&self, path: &str) -> bool {
        self.rows_of(path).is_some() || self.awaits_rows_of(path)
    }

    pub(in crate::files) fn cards_under_row(
        &self,
        file: usize,
        after_row: usize,
        look: &RowsLook,
        cx: &mut Context<AllChangesTab>,
    ) -> AnyElement {
        let is_split = self
            .searched_column(file)
            .is_some_and(|column| column.is_split());
        let gutters: Vec<f32> = self
            .files
            .get(file)
            .and_then(|it| self.column_cache.get(&it.change.path))
            .map(|it| {
                it.columns
                    .iter()
                    .map(|column| column.gutter_width)
                    .collect()
            })
            .unwrap_or_default();
        let is_boxed = self.stepped_box().is_some_and(|(stepped_file, rows)| {
            stepped_file == file && is_gap_within(&rows, after_row)
        });
        let columns: Vec<Vec<AnyElement>> = (0..if is_split { 2 } else { 1 })
            .map(|column| {
                let cards: Vec<AnyElement> = self
                    .cards
                    .get(file)
                    .into_iter()
                    .flatten()
                    .filter(|it| it.column == column && it.placement.after_row == after_row)
                    .filter_map(|it| card(self, it.placement.card, cx))
                    .map(IntoElement::into_any_element)
                    .collect();
                let gutter = *gutters.get(column).unwrap_or(&0.0);
                let stack = div()
                    .flex()
                    .flex_col()
                    .gap(px(CARD_MARGIN))
                    .pl(px(gutter + CARD_SIDE_MARGIN))
                    .pr(px(CARD_SIDE_MARGIN))
                    .py(px(CARD_MARGIN))
                    .children(cards);
                // Beside the stack, so that they reach the foot of a taller other column.
                let sides = is_boxed.then(|| stepped_box_past_cards(gutter, look.colors));
                sides
                    .into_iter()
                    .chain([stack.into_any_element()])
                    .collect()
            })
            .collect();
        side_by_side(columns.into_iter(), look)
            .bg(look.colors.background())
            .into_any_element()
    }

    /// `path` read into other rows: its comments and the composer stay on the
    /// lines they quote, a gone file's on those they were written on.
    pub(super) fn follow_quotes(
        &mut self,
        path: &str,
        previous: Option<&FileRows>,
        is_file_gone: bool,
        cx: &mut Context<AllChangesTab>,
    ) {
        let Some(rows) = self.rows_of(path) else {
            return;
        };
        if is_file_gone || previous == Some(rows.as_ref()) {
            return;
        }
        let scope = self.scope_read(cx);
        follow_comments(&self.worktree, path, &rows.unified, scope, cx);
        if let Some(composer) = &mut self.composer {
            composer.follow_lines(path, &rows.unified, scope);
        }
    }

    /// After a layout, as a composer's height is known only then. A comment is
    /// gone to by the lines it quotes, a composer only as far as shows it.
    pub(in crate::files) fn show_revealed_card(&mut self, cx: &mut Context<AllChangesTab>) {
        let Some(mut revealed) = self.revealed_card.take() else {
            return;
        };
        let Some(item) = self.item_holding(revealed.card) else {
            if self.awaits_rows_of(&revealed.path) {
                self.revealed_card = Some(revealed);
            }
            return;
        };
        if let CardKey::Comment(_) = revealed.card
            && let Some(quoted) = self.first_quoted_item(revealed.card)
        {
            self.go_to_item(quoted, Place::UnderContextRows, cx);
            return cx.notify();
        }
        let view = self.list.viewport_bounds();
        match self.list.bounds_for_item(item) {
            None if revealed.frames_left == 0 => return,
            None => {
                self.list.scroll_to(ListOffset {
                    item_ix: item - self.rows_just_above(item),
                    offset_in_item: px(0.0),
                });
                revealed.frames_left -= 1;
                self.revealed_card = Some(revealed);
            }
            Some(bounds) => {
                let top = view.top() + px(HEADER_HEIGHT);
                let span = f32::from(bounds.top() - top)..f32::from(bounds.bottom() - top);
                let view_height = f32::from(view.bottom() - top);
                let distance = scroll_showing(span, 0.0, view_height);
                if distance == 0.0 {
                    return;
                }
                self.list.scroll_by(px(distance));
            }
        }
        self.note_scrolled();
        cx.notify();
    }

    /// No further than a card, which may be taller than the view: the one under
    /// it would never be laid out.
    fn rows_just_above(&self, item: usize) -> usize {
        let above = self.items.iter().take(item).rev();
        above
            .take(CONTEXT_ROWS_ABOVE_A_CHANGE)
            .take_while(|item| matches!(item, Item::Row { .. }))
            .count()
    }

    /// A file about to be read keeps it: its card comes back with the rows.
    pub(in crate::files) fn take_keyboard_from_undrawn_composer(
        &self,
        window: &mut Window,
        cx: &mut App,
    ) {
        let is_coming_back = self.composer.as_ref().is_some_and(|composer| {
            let path = composer.path();
            self.awaits_rows_of(path) && self.near.contains(path) && !self.is_collapsed(path)
        });
        if self.composer_item.is_none() && !is_coming_back {
            take_keyboard_from_composer(self, window, cx);
        }
    }
}

impl HostsReviewCards for AllChangesTab {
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
        self.file_rows(self.file_of(path)?).cloned()
    }

    fn scope_read(&self, _: &App) -> ChangeScope {
        let order = self.read_with.as_ref();
        order.map_or(ChangeScope::Modified, |order| {
            scope_read_against(&order.since)
        })
    }

    fn awaits_rows_of(&self, path: &str) -> bool {
        let file = self.file_of(path).and_then(|file| self.files.get(file));
        file.is_some_and(|file| matches!(file.content, Content::Unread))
    }

    /// Its file expanded; one still to be read is brought near, to be read.
    fn reveal_card(&mut self, card: CardKey, path: &str) {
        self.reveal = None;
        self.kept_place = None;
        self.revealed_card = Some(RevealedCard {
            card,
            path: path.to_owned(),
            frames_left: FRAMES_TO_SETTLE,
        });
        self.collapsed.remove(path);
        if self.awaits_rows_of(path)
            && let Some(header) = self.header_of(path)
        {
            self.list.scroll_to(ListOffset {
                item_ix: header,
                offset_in_item: px(0.0),
            });
        }
    }

    fn follow_cards(&mut self, cx: &mut Context<AllChangesTab>) {
        self.rebuild(cx);
    }
}

#[cfg(test)]
pub(crate) mod tests;
