//! What a worktree's row says and shows, from what is known of the worktree. See
//! docs/design/worktrees/sidebar.md.

use gpui::Entity;
use multishell_core::model::worktree::Worktree;
use multishell_git::MergeState;
use multishell_ui::components::text_field::TextField;
use multishell_ui::metrics::Metrics;
use multishell_ui::text_width::TextWidth;

use super::worktree_row::{
    RowGitState, StageText, WorktreeRowLook, badges_width, name_room, row_activities,
    row_branch_form,
};
use crate::git_state::{merged_summary, merged_tooltip, row_badge_fit};
use crate::services::{ServiceMarks, ServiceWords};
use crate::spoken::{self, SpokenWorktree};
use crate::worktrees::{AutoRenameState, BaseUpdateStep, WorktreeTabs, kind_text, step_words};

pub(super) struct WorktreeRowFacts<'a> {
    pub(super) worktree: &'a Worktree,
    pub(super) custom_name: Option<&'a str>,
    /// Open while the user renames it.
    pub(super) name_field: Option<Entity<TextField>>,
    pub(super) is_selected: bool,
    pub(super) tabs: WorktreeTabs,
    pub(super) git: RowGitState,
    pub(super) merge_state: Option<&'a MergeState>,
    pub(super) services: ServiceMarks,
    pub(super) service_words: Option<ServiceWords>,
    pub(super) stage: Option<StageText>,
    pub(super) base_update: Option<BaseUpdateStep>,
    pub(super) auto_rename: Option<&'a AutoRenameState>,
}

/// How wide a row is, and how its text is measured.
#[derive(Clone, Copy)]
pub(super) struct RowMeasure<'a> {
    pub(super) row_width: f32,
    /// What `badge_room` leaves of `row_width`.
    pub(super) badge_room: f32,
    pub(super) metrics: Metrics,
    pub(super) width_of: TextWidth<'a>,
}

pub(super) fn row_look(facts: WorktreeRowFacts<'_>, measure: RowMeasure<'_>) -> WorktreeRowLook {
    let WorktreeRowFacts {
        worktree,
        custom_name,
        name_field,
        is_selected,
        tabs,
        git,
        merge_state,
        services,
        service_words,
        stage,
        base_update,
        auto_rename,
    } = facts;
    let RowMeasure {
        row_width,
        badge_room,
        metrics,
        width_of,
    } = measure;
    let merge_state = merge_state.filter(|_| git.shows_merged);
    let activities =
        |crowded_stop| row_activities(stage.clone(), base_update, crowded_stop, auto_rename);
    let uncrowded_activities = activities(None);
    let (fit, badges_width) = row_badge_fit(badge_room, |fit| {
        badges_width(
            &git,
            services,
            tabs.terminal_count,
            &uncrowded_activities,
            fit,
            metrics,
            width_of,
        )
    });
    let activities = activities(git.crowded_stop(fit));
    let branch = worktree.name();
    let (running, failed) = match stage {
        Some(StageText::Running(title)) => (Some(title), None),
        Some(StageText::Failed(title)) => (None, Some(title)),
        None => (None, None),
    };
    let auto_rename_failure = match auto_rename {
        Some(AutoRenameState::Failed(reason)) => Some(reason),
        Some(AutoRenameState::Running) | None => None,
    };
    let spoken = spoken::worktree(SpokenWorktree {
        branch: &branch,
        custom_name,
        kind_in_sentence: kind_text(worktree, true),
        is_selected,
        state: tabs.state,
        running,
        failed,
        is_auto_renaming: auto_rename == Some(&AutoRenameState::Running),
        has_auto_rename_failed: auto_rename_failure.is_some(),
        is_locked: worktree.is_locked,
        merged: merged_summary(merge_state),
        git_summary: git.summary(),
        services: service_words.as_ref().map(|it| it.spoken.clone()),
        terminal_count: tabs.terminal_count,
    });
    let is_under_name = custom_name.is_some() || name_field.is_some();
    let room = name_room(row_width, metrics, badges_width);
    WorktreeRowLook {
        name: row_branch_form(&branch, is_under_name, room, metrics, width_of),
        custom_name: custom_name.map(str::to_owned),
        name_field,
        branch,
        kind: kind_text(worktree, false),
        state: tabs.state,
        activities,
        merged_tooltip: merged_tooltip(merge_state),
        spoken,
        spoken_hint: auto_rename_failure.cloned(),
        spoken_value: base_update.map(step_words),
        tab_count: tabs.terminal_count,
        is_selected,
        git,
        services,
        service_words,
        fit,
    }
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::ProjectId;
    use std::path::Path;

    use multishell_git::MergeEvidence;
    use multishell_ui::metrics::DEFAULT_UI_FONT_SIZE;
    use multishell_ui::text_width::TextFace;

    use super::super::worktree_row::{RowActivity, badge_room};
    use super::*;

    const ROOMY: f32 = 2000.0;

    fn on_branch(branch: &str) -> Worktree {
        let mut worktree =
            Worktree::new(Path::new("/w/feat"), ProjectId::new("/w"), "abc".to_owned());
        worktree.branch = Some(branch.to_owned());
        worktree
    }

    fn quiet(worktree: &Worktree) -> WorktreeRowFacts<'_> {
        WorktreeRowFacts {
            worktree,
            custom_name: None,
            name_field: None,
            is_selected: false,
            tabs: WorktreeTabs::default(),
            git: RowGitState::default(),
            merge_state: None,
            services: ServiceMarks::default(),
            service_words: None,
            stage: None,
            base_update: None,
            auto_rename: None,
        }
    }

    fn look_across(row_width: f32, facts: WorktreeRowFacts<'_>) -> WorktreeRowLook {
        let width_of = |text: &str, _: TextFace, size: f32| text.chars().count() as f32 * size;
        let metrics = Metrics::new(DEFAULT_UI_FONT_SIZE);
        let measure = RowMeasure {
            row_width,
            badge_room: badge_room(row_width, metrics, &width_of),
            metrics,
            width_of: &width_of,
        };
        row_look(facts, measure)
    }

    #[test]
    fn a_stage_is_drawn_and_said_as_running_or_as_failed() {
        let feat = on_branch("feat");
        for (stage, drawn, said) in [
            (
                StageText::Running("Removing".to_owned()),
                RowActivity::Running("Removing".to_owned()),
                "Removing",
            ),
            (
                StageText::Failed("Removing".to_owned()),
                RowActivity::Failed("Removing".to_owned()),
                "failed: Removing",
            ),
        ] {
            let look = look_across(
                ROOMY,
                WorktreeRowFacts {
                    stage: Some(stage),
                    ..quiet(&feat)
                },
            );

            assert_eq!(look.activities, [drawn]);
            let parts: Vec<&str> = look.spoken.split(", ").collect();
            assert!(parts.contains(&said), "{}", look.spoken);
        }
    }

    #[test]
    fn a_merge_is_said_only_where_the_row_draws_its_badge() {
        let feat = on_branch("feat");
        let merged = MergeState::Merged {
            evidence: MergeEvidence::Ancestor,
            into: "main".to_owned(),
        };
        let look = |shows_merged| {
            let git = RowGitState {
                shows_merged,
                ..RowGitState::default()
            };
            look_across(
                ROOMY,
                WorktreeRowFacts {
                    git,
                    merge_state: Some(&merged),
                    ..quiet(&feat)
                },
            )
        };

        assert!(look(true).merged_tooltip.is_some());
        assert_eq!(look(false).merged_tooltip, None);
        assert!(look(true).spoken.contains("main"));
        assert!(!look(false).spoken.contains("main"));
    }

    #[test]
    fn a_failed_auto_rename_gives_its_reason_as_the_hint_and_not_in_the_label() {
        let feat = on_branch("feat");
        let failed = AutoRenameState::Failed("no quota".to_owned());

        let look = look_across(
            ROOMY,
            WorktreeRowFacts {
                auto_rename: Some(&failed),
                ..quiet(&feat)
            },
        );

        assert_eq!(look.spoken_hint.as_deref(), Some("no quota"));
        assert!(!look.spoken.contains("no quota"));
    }
}
