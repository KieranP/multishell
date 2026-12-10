//! What a banner is about, and the tag it is posted under: a second report
//! about one pane replaces its banner rather than stacking beside it.

use std::path::PathBuf;

use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::SessionId;
use multishell_daemon::control::wire_uuid;
use uuid::Uuid;

/// The prefixes keep the two apart: a worktree at a path spelled like a UUID
/// would otherwise take a pane's banner down with it.
const PANE_PREFIX: &str = "session:";
const WORKTREE_PREFIX: &str = "worktree:";

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum NotificationSubject {
    Pane(SessionId),
    /// A report naming only a directory.
    Worktree(WorktreeId),
}

impl NotificationSubject {
    pub(crate) fn tag(&self) -> String {
        match self {
            NotificationSubject::Pane(id) => format!("{PANE_PREFIX}{}", wire_uuid::text(id.uuid())),
            NotificationSubject::Worktree(path) => {
                format!("{WORKTREE_PREFIX}{}", path.display())
            }
        }
    }

    /// `None` for a tag this app did not post.
    pub(crate) fn from_tag(tag: &str) -> Option<NotificationSubject> {
        if let Some(id) = tag.strip_prefix(PANE_PREFIX) {
            let id = Uuid::parse_str(id).ok()?;
            return Some(NotificationSubject::Pane(SessionId::from_uuid(id)));
        }
        let path = tag.strip_prefix(WORKTREE_PREFIX)?;
        Some(NotificationSubject::Worktree(PathBuf::from(path)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worktree_and_a_pane_never_share_a_tag() {
        let id = SessionId::new();
        let worktree = PathBuf::from(wire_uuid::text(id.uuid()));
        assert_ne!(
            NotificationSubject::Pane(id).tag(),
            NotificationSubject::Worktree(worktree).tag()
        );
    }

    #[test]
    fn a_banners_subject_is_read_back_off_its_tag() {
        for subject in [
            NotificationSubject::Pane(SessionId::new()),
            NotificationSubject::Worktree(PathBuf::from("/w/repo")),
        ] {
            assert_eq!(NotificationSubject::from_tag(&subject.tag()), Some(subject));
        }
        assert_eq!(NotificationSubject::from_tag("session:not-a-uuid"), None);
        assert_eq!(NotificationSubject::from_tag("other"), None);
    }
}
