//! Writing a comment under its lines, in a tab that hosts review cards. The
//! draft is the tab's, so hiding it or a switch of layout keeps what was typed.

use std::ops::RangeInclusive;
use std::sync::Arc;

use gpui::{App, AppContext, Context, Entity, FocusHandle, Focusable, Subscription, Window};
use multishell_core::model::review_comment::{DiffSide, ReviewComment, ReviewCommentId};
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::WorktreeId;

use super::cards::{DRAFT_LINES, draft_colors};
use super::line_selection::{LineSelection, quote_of};
use super::placement::{CardKey, CardLines, PlacedCard, placements};
use crate::components::text_field::{TextField, TextFieldEvent};
use crate::files::diff_rows::{DiffRow, FileRows};
use crate::review_comments::{
    change_comments, comments_in, line_label::composer_label, remove_comment,
};
use crate::words::t;

pub(crate) struct ReviewComposer {
    path: String,
    side: DiffSide,
    lines: RangeInclusive<u32>,
    /// The lines' text when it opened: a read landing while the user types
    /// would otherwise quote whatever moved onto those numbers.
    quote: Vec<String>,
    scope: ChangeScope,
    editing: Option<ReviewCommentId>,
    pub(super) field: Entity<TextField>,
    pub(super) has_text: bool,
    _field_events: Subscription,
}

impl ReviewComposer {
    /// As a comment's: the committed side only under the scope it opened in.
    fn applies_under(&self, scope: ChangeScope) -> bool {
        self.side == DiffSide::OnDisk || self.scope == scope
    }

    fn card_lines(&self) -> CardLines {
        CardLines {
            card: CardKey::Composer,
            side: self.side,
            lines: self.lines.clone(),
        }
    }

    pub(super) fn label(&self) -> String {
        composer_label(self.side, &self.lines)
    }

    pub(super) fn commit_title(&self) -> String {
        match self.editing {
            Some(_) => t!("review-save"),
            None => t!("review-add"),
        }
    }

    pub(crate) fn path(&self) -> &str {
        &self.path
    }

    pub(crate) fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.focus_handle(cx)
    }

    /// What was typed, `None` for nothing but whitespace.
    fn draft(&self, cx: &App) -> Option<String> {
        let text = self.field.read(cx).text().trim().to_owned();
        (!text.is_empty()).then_some(text)
    }

    /// After a read of its file, onto the lines it quotes; it stays put where
    /// they are not found.
    pub(crate) fn follow_lines(&mut self, path: &str, rows: &[DiffRow], scope: ChangeScope) {
        if self.path != path || !self.applies_under(scope) {
            return;
        }
        let near = *self.lines.start();
        if let Some(lines) = super::nearest_block(&self.quote, rows, self.side, near) {
            self.lines = lines;
        }
    }
}

/// What a composer opens on.
struct Opening {
    path: String,
    side: DiffSide,
    lines: RangeInclusive<u32>,
    quote: Vec<String>,
    scope: ChangeScope,
    editing: Option<ReviewCommentId>,
    text: String,
}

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
        let mut comments = comments_in(self.review_worktree(), cx).iter();
        let Some(path) = comments.find(|it| it.id == id).map(|it| it.path.clone()) else {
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
        let columns = match &rows.split {
            Some(split) if is_split => vec![
                (Some(DiffSide::Committed), &split.committed),
                (Some(DiffSide::OnDisk), &split.on_disk),
            ],
            _ => vec![(None, &rows.unified)],
        };
        let mut placed = Vec::new();
        for (column, (side, drawn)) in columns.into_iter().enumerate() {
            let cards = self.cards_on(path, side, cx);
            let placements = placements(&cards, drawn).into_iter();
            placed.extend(placements.map(|placement| PlacedCard { column, placement }));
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
        let comment = comments_in(self.review_worktree(), cx)
            .iter()
            .find(|it| it.id == id && it.is_pending());
        let Some(comment) = comment else {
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
        let edited = comments_in(self.review_worktree(), cx)
            .iter()
            .find(|it| Some(it.id) == composer.editing);
        edited.is_none_or(|comment| comment.text().trim() != draft)
    }
}

/// Only a composer on screen: one the scope hides, or whose side the file no
/// longer has, would block every +.
fn holds_unsaved_shown_text<V: HostsReviewCards>(view: &V, cx: &App) -> bool {
    let is_shown = view.composer().is_some_and(|composer| {
        let has_lines = |rows: Arc<FileRows>| {
            let mut rows = rows.unified.iter();
            rows.any(|row| row.is_on(composer.side) && row.number_on(composer.side).is_some())
        };
        composer.applies_under(view.scope_read(cx))
            && (view.awaits_rows_of(&composer.path)
                || view.rows_of(&composer.path).is_some_and(has_lines))
    });
    is_shown && view.holds_unsaved_text(cx)
}

fn open_composer<V: HostsReviewCards>(
    view: &mut V,
    opening: Opening,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    if holds_unsaved_shown_text(view, cx) {
        // Scrolled away or collapsed, it would leave the press looking broken.
        if let Some(path) = view.composer().map(|it| it.path.clone()) {
            view.reveal_card(CardKey::Composer, &path);
        }
        return view.follow_cards(cx);
    }
    let colors = draft_colors(cx);
    let text = opening.text;
    let has_text = !text.trim().is_empty();
    let field = cx.new(|cx| {
        let mut field = TextField::new(colors, window, cx)
            .multi_line(DRAFT_LINES..=DRAFT_LINES)
            .breaking_lines_on_return()
            .with_placeholder(t!("review-composer-placeholder").into());
        field.set_text(&text, cx);
        field
    });
    let field_events =
        cx.subscribe_in(
            &field,
            window,
            |view: &mut V, _, event, window, cx| match event {
                TextFieldEvent::Commit(_) => view.commit_composer(window, cx),
                TextFieldEvent::Cancel => view.close_composer(window, cx),
                TextFieldEvent::Changed(text) => {
                    let has_text = !text.trim().is_empty();
                    if let Some(composer) = view.composer_slot()
                        && composer.has_text != has_text
                    {
                        composer.has_text = has_text;
                        cx.notify();
                    }
                }
            },
        );
    window.focus(&field.focus_handle(cx), cx);
    let path = opening.path.clone();
    *view.composer_slot() = Some(ReviewComposer {
        path: opening.path,
        side: opening.side,
        lines: opening.lines,
        quote: opening.quote,
        scope: opening.scope,
        editing: opening.editing,
        field,
        has_text,
        _field_events: field_events,
    });
    view.reveal_card(CardKey::Composer, &path);
    view.follow_cards(cx);
}

/// For a composer its scope, a read or a collapse hides: the keyboard would
/// stay in a field no longer drawn, the tab's own keys dead until a click.
pub(crate) fn take_keyboard_from_composer<V: HostsReviewCards>(
    view: &V,
    window: &mut Window,
    cx: &mut App,
) {
    let has_keyboard = |composer: &ReviewComposer| composer.focus_handle(cx).is_focused(window);
    if view.composer().is_some_and(has_keyboard) {
        let tab = view.focus_handle(cx);
        window.defer(cx, move |window, cx| window.focus(&tab, cx));
    }
}

/// `None` where nothing was saved. An Edit whose comment was sent or removed
/// meanwhile saves as a new comment, so the text is not lost.
fn save_composed<V: HostsReviewCards>(view: &V, cx: &mut Context<V>) -> Option<()> {
    let composer = view.composer()?;
    let text = composer.draft(cx)?;
    let worktree = view.review_worktree();
    let edited = comments_in(worktree, cx)
        .iter()
        .find(|it| Some(it.id) == composer.editing && it.is_pending())
        .map(|it| it.id);
    if let Some(edited) = edited {
        change_comments(worktree, cx, |comments| {
            if let Some(comment) = comments.iter_mut().find(|it| it.id == edited) {
                comment.edit(text);
            }
        });
        return Some(());
    }
    if composer.quote.is_empty() {
        return None;
    }
    let mut comment = ReviewComment::new(
        composer.path.clone(),
        composer.side,
        composer.scope,
        composer.lines.clone(),
        composer.quote.clone(),
        text,
    );
    let now = view
        .rows_of(&composer.path)
        .map(|rows| quote_of(&rows.unified, composer.side, &composer.lines));
    if now.as_ref() != Some(&composer.quote) {
        comment.note_lines_changed();
    }
    change_comments(worktree, cx, |comments| comments.push(comment)).then_some(())
}
