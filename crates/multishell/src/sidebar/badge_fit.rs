//! What a crowded worktree row keeps of its badges. See
//! docs/design/worktrees/line-count-badge.md.

use crate::git_state::GitBadgeForm;

/// What a crowded row keeps of its badges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RowBadgeFit {
    pub(super) shows_count: bool,
    /// The pull request's and the CI run's glyphs.
    pub(super) shows_services: bool,
    /// `None` drops the lock, the merged glyph and the counts.
    pub(super) git: Option<GitBadgeForm>,
}

const EVERY_BADGE: RowBadgeFit = RowBadgeFit {
    shows_count: true,
    shows_services: true,
    git: Some(GitBadgeForm::Full),
};

#[cfg(test)]
pub(super) const CROWDED: RowBadgeFit = RowBadgeFit {
    shows_count: false,
    shows_services: false,
    git: None,
};

const GIT_ALONE: RowBadgeFit = RowBadgeFit {
    shows_count: false,
    shows_services: false,
    git: Some(GitBadgeForm::Full),
};

/// Widest first: the terminal count goes whole, then the services' glyphs,
/// then the counts narrow, then all git state goes. The name truncates before any of it.
const ROW_BADGE_FITS: [RowBadgeFit; 6] = [
    EVERY_BADGE,
    RowBadgeFit {
        shows_count: false,
        ..EVERY_BADGE
    },
    GIT_ALONE,
    RowBadgeFit {
        git: Some(GitBadgeForm::WithoutFiles),
        ..GIT_ALONE
    },
    RowBadgeFit {
        git: Some(GitBadgeForm::Essentials),
        ..GIT_ALONE
    },
    RowBadgeFit {
        git: None,
        ..GIT_ALONE
    },
];

/// The widest fit whose badges take no more than `room`, the narrowest where
/// none does, and the width its badges take.
pub(super) fn row_badge_fit(
    room: f32,
    width_of: impl Fn(RowBadgeFit) -> f32,
) -> (RowBadgeFit, f32) {
    let mut fitted = (ROW_BADGE_FITS[0], 0.0);
    for fit in ROW_BADGE_FITS {
        fitted = (fit, width_of(fit));
        if fitted.1 <= room {
            break;
        }
    }
    fitted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crowded_row_drops_its_count_then_its_services_then_narrows_and_drops_its_counts() {
        let width = |fit: RowBadgeFit| {
            let git = match fit.git {
                Some(GitBadgeForm::Full) => 60.0,
                Some(GitBadgeForm::WithoutFiles) => 40.0,
                Some(GitBadgeForm::Essentials) => 30.0,
                None => 0.0,
            };
            let services = if fit.shows_services { 25.0 } else { 0.0 };
            git + services + if fit.shows_count { 20.0 } else { 0.0 }
        };
        let fit = |room| row_badge_fit(room, width).0;
        assert_eq!(row_badge_fit(105.0, width), (ROW_BADGE_FITS[0], 105.0));
        assert_eq!(row_badge_fit(10.0, width), (ROW_BADGE_FITS[5], 0.0));
        assert_eq!(fit(104.0), ROW_BADGE_FITS[1]);
        assert!(fit(85.0).shows_services && !fit(85.0).shows_count);
        assert_eq!(fit(84.0), ROW_BADGE_FITS[2]);
        assert_eq!(fit(60.0).git, Some(GitBadgeForm::Full));
        assert_eq!(fit(45.0).git, Some(GitBadgeForm::WithoutFiles));
        assert_eq!(fit(30.0).git, Some(GitBadgeForm::Essentials));
        assert!(!fit(45.0).shows_services);
        assert_eq!(fit(10.0), ROW_BADGE_FITS[5]);
    }
}
