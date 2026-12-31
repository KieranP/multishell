//! Writing a comment under its lines, in a tab that hosts review cards. The
//! draft is the tab's, so hiding it or a switch of layout keeps what was typed.

use std::ops::RangeInclusive;
use std::sync::Arc;

use gpui::{App, AppContext, Context, Entity, FocusHandle, Focusable, Subscription, Window};
use multishell_core::model::review_comment::{DiffSide, ReviewComment, ReviewCommentId};
use multishell_core::model::settings::ChangeScope;
use multishell_core::trimming::trimmed_of_all_whitespace_or_none;
use multishell_ui::components::text_field::{TextField, TextFieldEvent};

use super::card_host::HostsReviewCards;
use super::cards::draft_colors;
use super::line_selection::quote_of;
use super::placement::{CardKey, CardLines};
use crate::files::diff::diff_rows::{DiffRow, FileRows};
use crate::review_comments::{change_comments, comment_in, line_label::composer_label};
use crate::words::t;

pub(crate) struct ReviewComposer {
    pub(in crate::files) path: String,
    pub(super) side: DiffSide,
    lines: RangeInclusive<u32>,
    /// The lines' text when it opened: a read landing while the user types
    /// would otherwise quote whatever moved onto those numbers.
    quote: Vec<String>,
    scope: ChangeScope,
    pub(super) editing: Option<ReviewCommentId>,
    pub(super) field: Entity<TextField>,
    pub(super) has_text: bool,
    _field_events: Subscription,
}

impl ReviewComposer {
    pub(super) fn applies_under(&self, scope: ChangeScope) -> bool {
        self.side.applies_under(self.scope, scope)
    }

    pub(super) fn card_lines(&self) -> CardLines {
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

    pub(crate) fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.focus_handle(cx)
    }

    /// What was typed, `None` for nothing but whitespace.
    pub(super) fn draft(&self, cx: &App) -> Option<String> {
        trimmed_of_all_whitespace_or_none(self.field.read(cx).text()).map(str::to_owned)
    }

    /// After a read of its file, onto the lines it quotes; it stays put where
    /// they are not found.
    pub(super) fn follow_lines(&mut self, path: &str, rows: &[DiffRow], scope: ChangeScope) {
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
pub(super) struct Opening {
    pub(super) path: String,
    pub(super) side: DiffSide,
    pub(super) lines: RangeInclusive<u32>,
    pub(super) quote: Vec<String>,
    pub(super) scope: ChangeScope,
    pub(super) editing: Option<ReviewCommentId>,
    pub(super) text: String,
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

pub(super) fn open_composer<V: HostsReviewCards>(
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
    let has_text = trimmed_of_all_whitespace_or_none(&text).is_some();
    let field = cx.new(|cx| {
        let mut field = TextField::new(colors, window, cx)
            .filling_an_editor_box()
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
                    let has_text = trimmed_of_all_whitespace_or_none(text).is_some();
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
pub(super) fn save_composed<V: HostsReviewCards>(view: &V, cx: &mut Context<V>) -> Option<()> {
    let composer = view.composer()?;
    let text = composer.draft(cx)?;
    let worktree = view.review_worktree();
    let edited = composer
        .editing
        .and_then(|id| comment_in(worktree, id, cx))
        .filter(|it| it.is_pending())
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
