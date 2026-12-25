//! What the tests of both tabs that host review cards set up and read.

use multishell_core::model::project::ProjectId;
use std::collections::BTreeSet;

use gpui::VisualTestContext;
use multishell_core::model::review_comment::{DiffSide, ReviewComment, ReviewCommentId};
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::store::{StateFile, WorkspaceStore};
use multishell_ui::components::text_field;
use tempfile::TempDir;

use crate::clicks_for_test::click;
use crate::review_comments::{change_comments, comments_in, set_comments_for_test};
use crate::workspace_state::set_store_for_test;

pub(crate) const WORKTREE: &str = "/repo";

/// The worktree the tabs here are on, its comments kept in the folder answered.
pub(crate) fn list_the_worktree(cx: &mut VisualTestContext) -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    let state = StateFile::new(folder.path().join("state.json"));
    let (mut store, _) = WorkspaceStore::restored_from(state);
    let repository = &ProjectId::new(WORKTREE);
    store.add_project(repository, None);
    let main = Worktree::new(repository, repository.clone(), "main".to_owned());
    store.replace_worktrees(vec![main], repository, &BTreeSet::new());
    cx.update(|_, cx| {
        set_store_for_test(store, cx);
        set_comments_for_test(folder.path().join("reviews"), cx);
        let bind = multishell_ui::key_binding::bind_keys_in;
        bind(text_field::KEY_CONTEXT, text_field::shortcuts(), cx);
        bind(
            crate::files::FIND_FIELD_KEY_CONTEXT,
            crate::find::field_shortcuts(),
            cx,
        );
        bind(
            text_field::MULTI_LINE_KEY_CONTEXT,
            text_field::multi_line_shortcuts(),
            cx,
        );
        bind(
            text_field::DRAFT_KEY_CONTEXT,
            text_field::draft_shortcuts(),
            cx,
        );
    });
    cx.run_until_parked();
    folder
}

pub(crate) fn comments(cx: &mut VisualTestContext) -> Vec<ReviewComment> {
    cx.update(|_, cx| comments_in(&WorktreeId::new(WORKTREE), cx).to_vec())
}

pub(crate) fn texts(cx: &mut VisualTestContext) -> Vec<String> {
    comments(cx).iter().map(|it| it.text().to_owned()).collect()
}

pub(crate) fn add_comment_on(
    path: &str,
    side: DiffSide,
    scope: ChangeScope,
    line: u32,
    quote: &str,
    cx: &mut VisualTestContext,
) -> ReviewCommentId {
    let comment = ReviewComment::new(
        path.to_owned(),
        side,
        scope,
        line..=line,
        vec![quote.to_owned()],
        "Guard it.".to_owned(),
    );
    let id = comment.id;
    cx.update(|_, cx| {
        let worktree = WorktreeId::new(WORKTREE);
        assert!(change_comments(&worktree, cx, |it| it.push(comment)));
    });
    cx.run_until_parked();
    id
}

#[track_caller]
pub(crate) fn click_button(selector: String, cx: &mut VisualTestContext) {
    click(&selector, cx);
}
