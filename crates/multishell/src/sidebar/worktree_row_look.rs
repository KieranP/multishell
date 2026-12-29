//! What a worktree's row says and shows, from what is known of the worktree. See
//! docs/design/worktrees/sidebar.md.

use std::borrow::Cow;

use gpui::{App, Entity};
use multishell_core::model::worktree::Worktree;
use multishell_daemon::SessionState;
use multishell_git::{MergeState, WorktreeStatus};
use multishell_ui::components::branch_name::BranchNameForm;
use multishell_ui::components::text_field::TextField;
use multishell_ui::metrics::Metrics;
use multishell_ui::text_width::TextWidth;

use super::Sidebar;
use super::badge_fit::{RowBadgeFit, row_badge_fit};
use super::worktree_row_width::{badges_width, name_room, row_branch_form};
use crate::git_state::{
    merge_state_of, merged_summary, merged_tooltip, shows_merged_badge, status_of,
    summary_unless_clean_and_in_sync,
};
use crate::services::{ServiceMarks, ServiceWords, marks_of};
use crate::spoken::{self, SpokenWorktree};
use crate::words::t;
use crate::workspace::uncovered_selected_worktree;
use crate::workspace_state::saved_workspace;
use crate::worktrees::{
    AutoRenameState, BaseUpdateStep, UpdateStop, WorktreeStage, WorktreeTabs, auto_rename_state,
    base_update_step, kind_text, kind_text_in_sentence, stage_of, stage_wording, step_words,
    stop_text, update_stop,
};

/// What runs on a row, or failed there, each drawn at its end with its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum RowActivity {
    Running(String),
    Failed(String),
    /// A click clears it, its reason read.
    AutoRenameFailed(String),
}

/// A create's or a removal's stage in words, as it runs or once it failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum StageText {
    Running(String),
    Failed(String),
}

/// A create or remove first, then an update from the base or a crowded row's stop, then Auto
/// Rename.
pub(super) fn row_activities(
    stage: Option<StageText>,
    base_update: Option<BaseUpdateStep>,
    crowded_stop: Option<String>,
    auto_rename: Option<&AutoRenameState>,
) -> Vec<RowActivity> {
    let mut activities = Vec::new();
    match stage {
        Some(StageText::Failed(title)) => activities.push(RowActivity::Failed(title)),
        Some(StageText::Running(title)) => activities.push(RowActivity::Running(title)),
        None => {}
    }
    activities.extend(base_update.map(step_words).map(RowActivity::Running));
    activities.extend(crowded_stop.map(RowActivity::Failed));
    match auto_rename {
        Some(AutoRenameState::Running) => {
            activities.push(RowActivity::Running(t!("sidebar-auto-renaming")));
        }
        Some(AutoRenameState::Failed(reason)) => activities.push(RowActivity::AutoRenameFailed(
            t!("sidebar-auto-rename-failed", reason = reason.clone()),
        )),
        None => {}
    }
    activities
}

/// What the row's git badges show, before the fit decides what stays.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct RowGitState {
    pub(super) is_locked: bool,
    pub(super) shows_merged: bool,
    /// Said in place of the status's counts.
    pub(super) stop: Option<UpdateStop>,
    /// `None` until git has answered.
    pub(super) status: Option<WorktreeStatus>,
}

impl RowGitState {
    /// The stop or the counts in words; `None` for a clean row in sync.
    fn summary(&self) -> Option<String> {
        let counts = || {
            self.status
                .as_ref()
                .and_then(summary_unless_clean_and_in_sync)
        };
        self.stop.map(stop_text).or_else(counts)
    }

    /// A row too crowded for its git state keeps a stop, as a warning's words.
    pub(super) fn crowded_stop(&self, fit: RowBadgeFit) -> Option<String> {
        self.stop.filter(|_| fit.git.is_none()).map(stop_text)
    }
}

pub(super) struct WorktreeRowLook {
    pub(super) name: BranchNameForm,
    /// The user's name, drawn over the branch, which drops to a second line.
    pub(super) custom_name: Option<String>,
    /// Open while the user renames it, over the branch line.
    pub(super) name_field: Option<Entity<TextField>>,
    pub(super) branch: String,
    /// `Main worktree`, `Linked worktree`: what the dot's tooltip names.
    pub(super) kind: String,
    /// The tabs' most urgent state; `None` draws the idle ring.
    pub(super) state: Option<SessionState>,
    pub(super) activities: Vec<RowActivity>,
    pub(super) merged_tooltip: Option<String>,
    pub(super) spoken: String,
    /// Why Auto Rename failed, too long to be said at every visit.
    pub(super) spoken_hint: Option<String>,
    /// What an update from the base is doing, so the label stays as it was.
    pub(super) spoken_value: Option<String>,
    pub(super) terminal_count: usize,
    pub(super) is_selected: bool,
    pub(super) git: RowGitState,
    pub(super) services: ServiceMarks,
    pub(super) service_words: Option<ServiceWords>,
    pub(super) fit: RowBadgeFit,
}

pub(super) struct WorktreeRowFacts<'a> {
    pub(super) worktree: &'a Worktree,
    pub(super) custom_name: Option<&'a str>,
    /// Open while the user renames it.
    pub(super) name_field: Option<Entity<TextField>>,
    pub(super) is_selected: bool,
    pub(super) tabs: WorktreeTabs,
    pub(super) git: RowGitState,
    pub(super) merge_state: Option<Cow<'a, MergeState>>,
    pub(super) services: ServiceMarks,
    pub(super) service_words: Option<ServiceWords>,
    pub(super) stage: Option<StageText>,
    pub(super) base_update: Option<BaseUpdateStep>,
    pub(super) auto_rename: Option<&'a AutoRenameState>,
}

impl Sidebar {
    /// All but the open name field and its glyphs' words, which only the drawn row has.
    pub(super) fn row_facts<'a>(
        &self,
        worktree: &'a Worktree,
        cx: &'a App,
    ) -> WorktreeRowFacts<'a> {
        let id = worktree.id();
        let services = marks_of(worktree, cx);
        let merge_state = merge_state_of(worktree, cx);
        WorktreeRowFacts {
            worktree,
            custom_name: saved_workspace(cx).and_then(|workspace| workspace.custom_name_of(id)),
            name_field: None,
            is_selected: uncovered_selected_worktree(cx) == Some(id),
            tabs: self.worktree_tabs.get(id).copied().unwrap_or_default(),
            git: row_git_state(worktree, services, merge_state.as_deref(), cx),
            merge_state,
            services,
            service_words: None,
            stage: stage_of(id, cx).map(stage_text),
            base_update: base_update_step(id, cx),
            auto_rename: auto_rename_state(id, cx),
        }
    }
}

pub(super) fn row_git_state(
    worktree: &Worktree,
    services: ServiceMarks,
    merge_state: Option<&MergeState>,
    cx: &App,
) -> RowGitState {
    let status = status_of(worktree.id(), cx);
    RowGitState {
        is_locked: worktree.is_locked,
        // A pull request's own glyph says it merged, and how.
        shows_merged: services.pull_request.is_none() && shows_merged_badge(merge_state, status),
        stop: update_stop(worktree.id(), cx),
        status: status.cloned(),
    }
}

fn stage_text(stage: &WorktreeStage) -> StageText {
    let (title, _) = stage_wording(stage);
    match stage.failure {
        Some(_) => StageText::Failed(title),
        None => StageText::Running(title),
    }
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
    let merge_state = merge_state.as_deref().filter(|_| git.shows_merged);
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
    let auto_rename_failure = auto_rename.and_then(AutoRenameState::failure);
    let spoken = spoken::worktree(SpokenWorktree {
        branch: &branch,
        custom_name,
        kind_in_sentence: kind_text_in_sentence(worktree),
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
        kind: kind_text(worktree),
        state: tabs.state,
        activities,
        merged_tooltip: merged_tooltip(merge_state),
        spoken,
        spoken_hint: auto_rename_failure.map(str::to_owned),
        spoken_value: base_update.map(step_words),
        terminal_count: tabs.terminal_count,
        is_selected,
        git,
        services,
        service_words,
        fit,
    }
}

#[cfg(test)]
impl RowGitState {
    pub(super) fn stopped_for_test() -> RowGitState {
        RowGitState {
            stop: Some(UpdateStop {
                method: multishell_git::UpdateMethod::Rebase,
                conflicts: 2,
            }),
            status: Some(WorktreeStatus {
                changed_files: 2,
                insertions: 9,
                ..WorktreeStatus::default()
            }),
            ..RowGitState::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_core::model::project::ProjectId;
    use multishell_git::MergeEvidence;
    use multishell_ui::metrics::DEFAULT_UI_FONT_SIZE;
    use multishell_ui::text_width::TextFace;

    use super::super::badge_fit::CROWDED;
    use super::super::worktree_row_width::badge_room;
    use super::*;
    use crate::git_state::GitBadgeForm;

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
            let is_said = look.spoken.split(", ").any(|part| part == said);
            assert!(is_said, "{}", look.spoken);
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
                    merge_state: Some(Cow::Borrowed(&merged)),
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

    #[test]
    fn a_stage_running_or_failed_comes_before_auto_rename_at_the_rows_end() {
        let failed = AutoRenameState::Failed("no name".to_owned());
        assert_eq!(
            row_activities(
                Some(StageText::Running("Running git worktree add…".to_owned())),
                None,
                None,
                Some(&failed)
            ),
            [
                RowActivity::Running("Running git worktree add…".to_owned()),
                RowActivity::AutoRenameFailed(
                    "Auto Rename failed: no name\nClick to clear.".to_owned()
                ),
            ]
        );
        assert_eq!(
            row_activities(
                Some(StageText::Failed("The post-create hook failed".to_owned())),
                None,
                None,
                None
            ),
            [RowActivity::Failed(
                "The post-create hook failed".to_owned()
            )]
        );
        assert!(row_activities(None, None, None, None).is_empty());
    }

    #[test]
    fn a_running_auto_rename_says_it_is_asking_the_agent() {
        assert_eq!(
            row_activities(None, None, None, Some(&AutoRenameState::Running)),
            [RowActivity::Running(
                "Auto Rename is asking the agent for a name".to_owned()
            )]
        );
    }

    #[test]
    fn an_update_from_the_base_names_its_step_before_auto_rename() {
        let running = AutoRenameState::Running;
        let activities = row_activities(None, Some(BaseUpdateStep::Fetching), None, Some(&running));
        assert_eq!(
            activities[0],
            RowActivity::Running("Fetching the base".to_owned())
        );
        assert_eq!(activities.len(), 2);
    }

    #[test]
    fn a_stop_is_spoken_in_place_of_the_counts_even_with_nothing_changed() {
        let counts = RowGitState {
            stop: None,
            ..RowGitState::stopped_for_test()
        };
        let unchanged = RowGitState {
            status: Some(WorktreeStatus::default()),
            ..RowGitState::stopped_for_test()
        };

        assert_eq!(counts.summary().as_deref(), Some("+9 −0"));
        assert_eq!(
            RowGitState::stopped_for_test().summary().as_deref(),
            Some("Rebasing · 2 conflicts")
        );
        assert_eq!(
            unchanged.summary(),
            RowGitState::stopped_for_test().summary()
        );
    }

    #[test]
    fn a_row_too_crowded_for_its_stop_keeps_it_as_a_warning_before_auto_rename() {
        let roomy = RowBadgeFit {
            git: Some(GitBadgeForm::Essentials),
            ..CROWDED
        };
        assert_eq!(RowGitState::stopped_for_test().crowded_stop(roomy), None);
        assert_eq!(RowGitState::default().crowded_stop(CROWDED), None);

        let updating = Some(BaseUpdateStep::Checking);
        let running = AutoRenameState::Running;
        let crowded = RowGitState::stopped_for_test().crowded_stop(CROWDED);
        let activities = row_activities(None, updating, crowded, Some(&running));

        assert_eq!(activities.len(), 3);
        assert_eq!(
            activities[1],
            RowActivity::Failed("Rebasing · 2 conflicts".to_owned())
        );
    }
}
