//! What a worktree's row and its badges take across, and what that leaves its name.

use gpui::FontWeight;
use multishell_ui::components::branch_name::{BranchNameForm, branch_name_form, split_branch_name};
use multishell_ui::components::progress_spinner::MINI_SPINNER_SIDE;
use multishell_ui::fonts::MEDIUM_WEIGHT;
use multishell_ui::metrics::{Metrics, SIDEBAR_ROW_SIDE_INSET, width_with_gaps};
use multishell_ui::text_width::{TextFace, TextWidth};

use super::badge_fit::RowBadgeFit;
use super::row_metrics::{SIDEBAR_GLYPH_GAP, worktree_indent};
use super::service_glyphs::service_glyphs_width;
use super::worktree_row_look::{RowActivity, RowGitState};
use crate::git_state::{GitBadge, git_counts_width};
use crate::services::ServiceMarks;
use crate::worktrees::stop_text;

pub(super) const COUNT_SIDE_PADDING: f32 = 6.0;

/// Held beside 9 and 10 alike, so the glyphs before the count stay put.
pub(super) const NARROWEST_COUNT: &str = "00";

pub(super) const COUNT_WEIGHT: FontWeight = FontWeight::SEMIBOLD;

/// What a crowded row keeps of its name, in the name's own face, before it
/// drops a badge.
pub(super) const NAME_KEPT_SAMPLE: &str = "abc…";

/// After a name, besides the gap before the badges.
pub(super) const NAME_TRAILING_GAP: f32 = 4.0;

/// The width the badges take at `fit`, for the row to pick the widest that leaves its name a few
/// characters. `activities` leaves out a crowded stop's warning, which depends on the fit.
pub(super) fn badges_width(
    git: &RowGitState,
    services: ServiceMarks,
    terminal_count: usize,
    activities: &[RowActivity],
    fit: RowBadgeFit,
    metrics: Metrics,
    width_of: TextWidth,
) -> f32 {
    let mut widths: Vec<f32> = activities
        .iter()
        .map(|it| activity_glyph_side(it, metrics))
        .collect();
    if git.crowded_stop(fit).is_some() {
        widths.push(metrics.badge());
    }
    if let Some(form) = fit.git {
        if git.is_locked {
            widths.push(metrics.small());
        }
        if git.shows_merged {
            widths.push(metrics.badge());
        }
        if let Some(stop) = git.stop {
            let face = TextFace::Interface(FontWeight::SEMIBOLD);
            widths.push(width_of(&stop_text(stop), face, metrics.badge()));
        } else if let Some(badge) = git
            .status
            .as_ref()
            .and_then(|status| GitBadge::of(status, form))
        {
            widths.push(git_counts_width(&badge, metrics, width_of));
        }
    }
    if fit.shows_services && services.count() > 0 {
        widths.push(service_glyphs_width(services, metrics));
    }
    if fit.shows_count && terminal_count > 0 {
        let digits = |count: &str| {
            let face = TextFace::InterfaceDigits(COUNT_WEIGHT);
            width_of(count, face, metrics.badge())
        };
        let count = digits(&terminal_count.to_string()).max(digits(NARROWEST_COUNT));
        widths.push(count + 2.0 * COUNT_SIDE_PADDING);
    }
    width_with_gaps(widths, SIDEBAR_GLYPH_GAP)
}

pub(super) fn activity_glyph_side(activity: &RowActivity, metrics: Metrics) -> f32 {
    match activity {
        RowActivity::Running(_) => MINI_SPINNER_SIDE,
        RowActivity::Failed(_) | RowActivity::AutoRenameFailed(_) => metrics.badge(),
    }
}

/// What a row under a project takes besides what follows its leading glyph:
/// the indent, the glyph, the gap after it and the far inset.
pub(super) fn width_around_glyph(metrics: Metrics) -> f32 {
    worktree_indent(metrics)
        + SIDEBAR_ROW_SIDE_INSET
        + metrics.pane_glyph_size()
        + SIDEBAR_GLYPH_GAP
}

/// What a worktree or pane row of `row_width` has beside its leading glyph.
pub(super) fn width_beside_glyph(row_width: f32, metrics: Metrics) -> f32 {
    row_width - width_around_glyph(metrics)
}

/// The badges and the gap before them, nothing where there are none.
fn badges_and_gap(badges_width: f32) -> f32 {
    if badges_width > 0.0 {
        SIDEBAR_GLYPH_GAP + badges_width
    } else {
        0.0
    }
}

/// The row's width with its names whole and badges `badges_width` wide kept.
pub(super) fn worktree_row_width(
    branch: &str,
    custom_name: Option<&str>,
    badges_width: f32,
    metrics: Metrics,
    width_of: TextWidth,
) -> f32 {
    let monospaced = |text: &str, size: f32| width_of(text, TextFace::Monospaced, size);
    let names = match custom_name {
        Some(name) => {
            let face = TextFace::Interface(MEDIUM_WEIGHT);
            width_of(name, face, metrics.secondary()).max(monospaced(branch, metrics.badge()))
        }
        None => {
            let (prefix, leaf) = split_branch_name(branch);
            monospaced(prefix, metrics.branch_name()) + monospaced(leaf, metrics.branch_name())
        }
    };
    width_around_glyph(metrics)
        + names.max(name_kept_width(metrics, width_of))
        + NAME_TRAILING_GAP
        + badges_and_gap(badges_width)
}

/// What a branch's name keeps beside badges, set aside even for a shorter one.
fn name_kept_width(metrics: Metrics, width_of: TextWidth) -> f32 {
    width_of(
        NAME_KEPT_SAMPLE,
        TextFace::Monospaced,
        metrics.branch_name(),
    )
}

/// What a row of `row_width` leaves its badges once its name keeps
/// `abc…` and the gap before them.
pub(super) fn badge_room(row_width: f32, metrics: Metrics, width_of: TextWidth) -> f32 {
    width_beside_glyph(row_width, metrics)
        - SIDEBAR_GLYPH_GAP
        - NAME_TRAILING_GAP
        - name_kept_width(metrics, width_of)
}

/// What the name has once badges `badges_width` wide are drawn.
pub(super) fn name_room(row_width: f32, metrics: Metrics, badges_width: f32) -> f32 {
    width_beside_glyph(row_width, metrics) - NAME_TRAILING_GAP - badges_and_gap(badges_width)
}

/// The branch's size: smaller on a line of its own under the user's name or
/// the field for one.
pub(super) fn branch_size(is_under_name: bool, metrics: Metrics) -> f32 {
    if is_under_name {
        metrics.badge()
    } else {
        metrics.branch_name()
    }
}

/// The widest form of a row's branch its room fits.
pub(super) fn row_branch_form(
    branch: &str,
    is_under_name: bool,
    room: f32,
    metrics: Metrics,
    width_of: TextWidth,
) -> BranchNameForm {
    let size = branch_size(is_under_name, metrics);
    branch_name_form(branch, room, &|text| {
        width_of(text, TextFace::Monospaced, size)
    })
}

#[cfg(test)]
mod tests {
    use super::super::badge_fit::CROWDED;

    use super::*;

    #[test]
    fn a_crowded_stops_warning_is_counted_in_the_width_its_badges_take() {
        let metrics = Metrics::new(multishell_ui::metrics::DEFAULT_UI_FONT_SIZE);
        let width = |git: &RowGitState| {
            let no_services = ServiceMarks::default();
            badges_width(git, no_services, 0, &[], CROWDED, metrics, &|_, _, _| 99.0)
        };

        assert_eq!(width(&RowGitState::stopped_for_test()), metrics.badge());
        assert_eq!(width(&RowGitState::default()), 0.0);
    }

    #[test]
    fn a_spinner_takes_the_same_width_at_the_largest_font_and_a_warning_grows() {
        let width = |ui_font_size, activity: RowActivity| {
            let (git, services) = (RowGitState::default(), ServiceMarks::default());
            let metrics = Metrics::new(ui_font_size);
            let activities = [activity];
            badges_width(
                &git,
                services,
                0,
                &activities,
                CROWDED,
                metrics,
                &|_, _, _| 0.0,
            )
        };
        let running = || RowActivity::Running("Removing".to_owned());
        let failed = || RowActivity::Failed("Failed".to_owned());

        assert_eq!(width(13.0, running()), 10.0);
        assert_eq!(width(18.0, running()), 10.0);
        assert!(width(18.0, failed()) > width(13.0, failed()));
    }

    #[test]
    fn a_count_of_one_digit_takes_the_width_of_two_and_three_take_their_own() {
        let metrics = Metrics::new(multishell_ui::metrics::DEFAULT_UI_FONT_SIZE);
        let fit = RowBadgeFit {
            shows_count: true,
            ..CROWDED
        };
        let width = |terminal_count| {
            let (git, services) = (RowGitState::default(), ServiceMarks::default());
            badges_width(
                &git,
                services,
                terminal_count,
                &[],
                fit,
                metrics,
                &|text, _, _| text.len() as f32 * 7.0,
            )
        };

        assert_eq!(width(9), 26.0);
        assert_eq!(width(10), width(9));
        assert_eq!(width(100), 33.0);
    }

    #[test]
    fn a_branch_under_a_custom_name_gives_up_its_prefix_too_but_at_its_smaller_size() {
        let width_of = |text: &str, _: TextFace, size: f32| text.chars().count() as f32 * size;
        let metrics = Metrics::new(multishell_ui::metrics::DEFAULT_UI_FONT_SIZE);
        let whole_when_small = 14.0 * metrics.badge();
        let drawn = |is_under_name, room| {
            row_branch_form("feature/search", is_under_name, room, metrics, &width_of)
                .into_drawn()
                .0
        };
        assert_eq!(drawn(true, whole_when_small).as_deref(), Some("feature/"));
        assert_eq!(drawn(false, whole_when_small).as_deref(), Some("…/"));
        assert_eq!(drawn(true, whole_when_small - 1.0).as_deref(), Some("…/"));
    }

    #[test]
    fn a_name_keeps_room_for_abc_and_an_ellipsis_in_its_own_face_before_a_badge_drops() {
        let width_of = |text: &str, face: TextFace, _: f32| match face {
            TextFace::Monospaced => text.chars().count() as f32 * 10.0,
            TextFace::Interface(_) | TextFace::InterfaceDigits(_) => {
                text.chars().count() as f32 * 5.0
            }
        };
        let metrics = Metrics::new(multishell_ui::metrics::DEFAULT_UI_FONT_SIZE);
        let wide = badge_room(400.0, metrics, &width_of);
        let room_without_name = 400.0
            - worktree_indent(metrics)
            - SIDEBAR_ROW_SIDE_INSET
            - metrics.pane_glyph_size()
            - 2.0 * SIDEBAR_GLYPH_GAP
            - NAME_TRAILING_GAP;
        assert_eq!(wide, room_without_name - 40.0);
    }

    #[test]
    fn a_row_at_its_own_width_draws_its_whole_name_and_every_badge_and_no_narrower_one_does() {
        let width_of = |text: &str, _: TextFace, size: f32| text.chars().count() as f32 * size;
        let metrics = Metrics::new(multishell_ui::metrics::DEFAULT_UI_FONT_SIZE);
        let badges = 60.0;
        for name in ["feature/search", "main", "a"] {
            let draws_whole = |row_width: f32| {
                let name_width =
                    |text: &str| width_of(text, TextFace::Monospaced, metrics.branch_name());
                let room = name_room(row_width, metrics, badges);
                badge_room(row_width, metrics, &width_of) >= badges && name_width(name) <= room
            };

            let width = worktree_row_width(name, None, badges, metrics, &width_of);

            assert!(draws_whole(width), "{name}");
            assert!(!draws_whole(width - 1.0), "{name}");
        }
    }

    #[test]
    fn a_renamed_row_is_as_wide_as_the_longer_of_its_name_and_the_branch_under_it() {
        let width_of = |text: &str, _: TextFace, size: f32| text.chars().count() as f32 * size;
        let metrics = Metrics::new(multishell_ui::metrics::DEFAULT_UI_FONT_SIZE);
        let width = |branch: &str, name: &str| {
            worktree_row_width(branch, Some(name), 0.0, metrics, &width_of)
        };
        let around = width_around_glyph(metrics) + NAME_TRAILING_GAP;

        assert_eq!(
            width("main", "A longer name"),
            around + 13.0 * metrics.secondary()
        );
        assert_eq!(
            width("feature/a-long-branch", "Short"),
            around + 21.0 * metrics.badge()
        );
    }
}
