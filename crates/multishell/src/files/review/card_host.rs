//! What a tab does to show review cards and a composer among its rows.

use std::sync::Arc;

use gpui::{App, Context, Focusable, Window};
use multishell_core::model::review_comment::{DiffSide, ReviewCommentId};
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::trimming::trimmed_of_all_whitespace;

use super::composer::{Opening, ReviewComposer, open_composer, save_composed};
use super::follow_comments;
use super::line_selection::{LineSelection, quote_of};
use super::placement::{CardKey, CardLines, PlacedCard, placements};
use crate::files::diff::diff_rows::FileRows;
use crate::files::diff::rows_column::{RowsColumn, column_rows};
use crate::review_comments::{comment_in, comments_in, remove_comment};

/// A tab whose rows comments are written on.
pub(crate) trait HostsReviewCards: Focusable + Sized + 'static {
    fn review_worktree(&self) -> &WorktreeId;
    fn composer(&self) -> Option<&ReviewComposer>;
    fn composer_slot(&mut self) -> &mut Option<ReviewComposer>;
    /// `path`'s rows as last read, `None` where the tab holds none.
    fn rows_of(&self, path: &str) -> Option<Arc<FileRows>>;
    /// The scope those rows were read under.
    fn scope_read(&self, cx: &App) -> ChangeScope;
    /// `path` is to be read, its cards placed once it is.
    fn awaits_rows_of(&self, _path: &str) -> bool {
        false
    }
    /// `path`'s card is to come into view once it is placed.
    fn reveal_card(&mut self, card: CardKey, path: &str);
    /// The composer opened, closed or moved to other lines, or a card is to be
    /// revealed.
    fn follow_cards(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }

    /// The comment's card, or the composer editing it in its place.
    fn reveal_comment(&mut self, id: ReviewCommentId, cx: &mut Context<Self>) {
        let comment = comment_in(self.review_worktree(), id, cx);
        let Some(path) = comment.map(|it| it.path.clone()) else {
            return;
        };
        let is_edited = self.composer().is_some_and(|it| it.editing == Some(id));
        let card = match is_edited {
            true => CardKey::Composer,
            false => CardKey::Comment(id),
        };
        self.reveal_card(card, &path);
        self.follow_cards(cx);
    }

    /// `path`'s cards on `side`, or on both: its comments, less one being
    /// edited, then the composer.
    fn cards_on(&self, path: &str, side: Option<DiffSide>, cx: &App) -> Vec<CardLines> {
        let scope = self.scope_read(cx);
        let is_shown = |on: DiffSide| side.is_none_or(|side| side == on);
        let composer = self
            .composer()
            .filter(|it| it.path == path && is_shown(it.side) && it.applies_under(scope));
        let edited = composer.and_then(|it| it.editing);
        comments_in(self.review_worktree(), cx)
            .iter()
            .filter(|it| it.path == path && is_shown(it.side) && it.applies_under(scope))
            .filter(|it| Some(it.id) != edited)
            .map(|it| CardLines {
                card: CardKey::Comment(it.id),
                side: it.side,
                lines: it.lines().clone(),
            })
            .chain(composer.map(ReviewComposer::card_lines))
            .collect()
    }

    /// `path`'s cards among its rows as drawn, a split's each in its side's
    /// column, in order down each column.
    fn placed_cards(
        &self,
        path: &str,
        rows: &FileRows,
        is_split: bool,
        cx: &App,
    ) -> Vec<PlacedCard> {
        let mut placed = Vec::new();
        for column in RowsColumn::drawn(rows, is_split) {
            let Some(drawn) = column_rows(rows, *column) else {
                continue;
            };
            let cards = self.cards_on(path, column.side(), cx);
            let placements = placements(&cards, drawn).into_iter();
            placed.extend(placements.map(|placement| PlacedCard {
                column: column.index(),
                placement,
            }));
        }
        placed
    }

    /// Refused over a composer holding text, which would lose what was typed.
    fn write_comment(
        &mut self,
        selection: LineSelection,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(rows) = self.rows_of(path) else {
            return;
        };
        let LineSelection { side, lines } = selection;
        let opening = Opening {
            path: path.to_owned(),
            side,
            quote: quote_of(&rows.unified, side, &lines),
            lines,
            scope: self.scope_read(cx),
            editing: None,
            text: String::new(),
        };
        open_composer(self, opening, window, cx);
    }

    /// A pending comment's card becomes the composer, holding its text.
    fn edit_comment(&mut self, id: ReviewCommentId, window: &mut Window, cx: &mut Context<Self>) {
        let comment = comment_in(self.review_worktree(), id, cx);
        let Some(comment) = comment.filter(|it| it.is_pending()) else {
            return;
        };
        let opening = Opening {
            path: comment.path.clone(),
            side: comment.side,
            lines: comment.lines().clone(),
            quote: comment.quote.clone(),
            scope: comment.scope,
            editing: Some(id),
            text: comment.text().to_owned(),
        };
        open_composer(self, opening, window, cx);
    }

    fn remove_comment(&mut self, id: ReviewCommentId, cx: &mut Context<Self>) {
        remove_comment(self.review_worktree(), id, cx);
    }

    /// The keyboard goes back to the tab, the field leaving with its card.
    fn close_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        *self.composer_slot() = None;
        window.focus(&self.focus_handle(cx), cx);
        self.follow_cards(cx);
    }

    /// Stays open with no text, or no lines to keep the comment by.
    fn commit_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if save_composed(self, cx).is_some() {
            self.close_composer(window, cx);
        }
    }

    /// Text that closing the tab would lose; an Edit left as it was loses nothing.
    fn holds_unsaved_text(&self, cx: &App) -> bool {
        let Some(composer) = self.composer() else {
            return false;
        };
        let Some(draft) = composer.draft(cx) else {
            return false;
        };
        let edited = composer
            .editing
            .and_then(|id| comment_in(self.review_worktree(), id, cx));
        edited.is_none_or(|comment| trimmed_of_all_whitespace(comment.text()) != draft)
    }

    /// `path` read into other rows: its comments and the composer stay on the lines they quote,
    /// a gone file's on those they were written on.
    fn follow_quotes(
        &mut self,
        path: &str,
        previous: Option<&FileRows>,
        is_file_gone: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(rows) = self.rows_of(path) else {
            return;
        };
        if is_file_gone || previous == Some(rows.as_ref()) {
            return;
        }
        let scope = self.scope_read(cx);
        follow_comments(self.review_worktree(), path, &rows.unified, scope, cx);
        if let Some(composer) = self.composer_slot() {
            composer.follow_lines(path, &rows.unified, scope);
        }
    }
}
