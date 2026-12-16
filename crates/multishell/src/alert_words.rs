//! What an alert says of a failure the state file, the daemon or git reports.

use std::path::Path;

use multishell_core::model::port_block::HIGHEST_PORT;
use multishell_core::store::{LoadError, SaveError};
use multishell_daemon::helper_socket::{SocketFailure, SocketFailureKind, system_reason};
use multishell_daemon::worktrees::RemovalRefusal;
use multishell_daemon::{ClientError, RequestFailure};

use crate::words::t;

/// git's own words for a `HEAD` naming a branch with no commit on it yet, the
/// second git 2.39's.
const NO_COMMITS: [&str; 2] = ["invalid reference: HEAD", "not a valid object name: 'HEAD'"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AlertWords {
    pub(crate) title: String,
    pub(crate) message: String,
}

impl AlertWords {
    fn new(title: String, message: String) -> AlertWords {
        AlertWords { title, message }
    }

    fn path_and_cause(title: String, path: &Path, cause: &str) -> AlertWords {
        AlertWords::new(title, format!("{}\n\n{cause}", path.display()))
    }
}

pub(crate) fn state_not_loaded(error: &LoadError) -> AlertWords {
    let message = match error {
        LoadError::Unreadable { backup, failure } => {
            let name = backup.file_name().unwrap_or(backup.as_os_str());
            t!(
                "error-unreadable-state-message",
                backup = name.to_string_lossy().into_owned(),
                reason = failure.to_string()
            )
        }
        LoadError::Unmovable { path, failure } => t!(
            "error-unmoved-state-message",
            path = path.display().to_string(),
            reason = failure.to_string()
        ),
        LoadError::DanglingLink { link, target } => t!(
            "error-dangling-state-link-message",
            link = link.display().to_string(),
            target = target.display().to_string()
        ),
    };
    AlertWords::new(t!("error-unreadable-state-title"), message)
}

pub(crate) fn state_not_saved(error: &SaveError, state_file: &Path) -> AlertWords {
    let title = t!("error-state-not-saved-title");
    match error {
        SaveError::GoneLinkTarget { link, target } => AlertWords::new(
            title,
            t!(
                "error-gone-state-link-message",
                link = link.display().to_string(),
                target = target.display().to_string()
            ),
        ),
        SaveError::Encode(error) => {
            AlertWords::path_and_cause(title, state_file, &error.to_string())
        }
        SaveError::Write(error) => {
            AlertWords::path_and_cause(title, state_file, &error.to_string())
        }
    }
}

pub(crate) fn socket_not_served(failure: &SocketFailure) -> AlertWords {
    let path = failure.path.display().to_string();
    let reason = match &failure.kind {
        SocketFailureKind::InUse => {
            return AlertWords::new(
                t!("error-another-app-title"),
                t!("error-another-app-message", path = path),
            );
        }
        SocketFailureKind::PathTooLong => t!("error-socket-path-too-long", path = path),
        SocketFailureKind::System { operation, errno } => t!(
            "error-socket-call-failed",
            operation = *operation,
            path = path,
            reason = system_reason(*errno),
            errno = errno.to_string()
        ),
    };
    AlertWords::new(
        t!("error-socket-title"),
        t!("error-socket-message", reason = reason),
    )
}

/// `host` is `None` for this machine.
pub(crate) fn git_not_found(host: Option<&str>) -> AlertWords {
    match host {
        None => AlertWords::new(
            t!("error-git-not-found-title"),
            t!("error-git-not-found-message"),
        ),
        Some(host) => AlertWords::new(
            t!("error-git-not-found-on-host-title", host = host),
            t!("error-git-not-found-on-host-message", host = host),
        ),
    }
}

pub(crate) fn too_many_open_files(errno: i32) -> AlertWords {
    AlertWords::new(
        t!("error-no-descriptor-title"),
        t!(
            "error-no-descriptor-message",
            reason = system_reason(errno),
            errno = errno.to_string()
        ),
    )
}

pub(crate) fn terminal_not_started(reason: &str) -> AlertWords {
    AlertWords::new(
        t!("error-something-went-wrong"),
        t!("error-terminal-not-started-message", reason = reason),
    )
}

pub(crate) fn note_not_written(error: &impl std::fmt::Display) -> AlertWords {
    AlertWords::new(
        t!("error-something-went-wrong"),
        t!("error-note-not-written-message", reason = error.to_string()),
    )
}

pub(crate) fn settings_not_exported(message: String) -> AlertWords {
    AlertWords::new(t!("error-unreadable-shared-settings-title"), message)
}

/// For a failure no alert is written for, in its own words.
pub(crate) fn something_went_wrong(error: String) -> AlertWords {
    AlertWords::new(t!("error-something-went-wrong"), error)
}

pub(crate) fn no_agent_chosen() -> AlertWords {
    AlertWords::new(t!("error-no-agent-title"), t!("error-no-agent-message"))
}

pub(crate) fn no_port_block(worktree_name: &str) -> AlertWords {
    AlertWords::new(
        t!("error-no-port-block-title"),
        t!(
            "error-no-port-block-message",
            worktree = worktree_name,
            highest = HIGHEST_PORT.to_string()
        ),
    )
}

pub(crate) fn link_not_opened(link: &str) -> AlertWords {
    AlertWords::new(
        t!("error-link-not-opened-title"),
        t!("error-link-not-opened-message", link = link),
    )
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn page_not_opened(reason: &str) -> AlertWords {
    AlertWords::new(t!("error-page-not-opened-title"), reason.to_owned())
}

pub(crate) fn worktree_not_added(error: &ClientError, host: Option<&str>) -> AlertWords {
    match error {
        ClientError::Refused(RequestFailure::NoGit) => git_not_found(host),
        ClientError::Refused(RequestFailure::Git(said))
            if NO_COMMITS.iter().any(|words| said.contains(words)) =>
        {
            AlertWords::new(t!("error-no-commits-title"), t!("error-no-commits-message"))
        }
        error => AlertWords::new(t!("error-worktree-not-created"), error.to_string()),
    }
}

pub(crate) fn worktree_not_removed(error: &ClientError, host: Option<&str>) -> AlertWords {
    let refusal = match error {
        ClientError::Refused(RequestFailure::NoGit) => return git_not_found(host),
        ClientError::Refused(RequestFailure::NotRemoved(refusal)) => refusal,
        error => return AlertWords::new(t!("error-worktree-not-removed"), error.to_string()),
    };
    let text = |path: &Path| path.display().to_string();
    match refusal {
        RemovalRefusal::Git(said) => {
            AlertWords::new(t!("error-worktree-not-removed"), said.clone())
        }
        RemovalRefusal::DirectoryKept { folder, said } => {
            let cause = said
                .clone()
                .unwrap_or_else(|| t!("error-trash-took-nothing"));
            AlertWords::path_and_cause(t!("error-trash-refused"), folder, &cause)
        }
        RemovalRefusal::RecordKept { folder, said } => {
            AlertWords::path_and_cause(t!("error-forget-refused"), folder, said)
        }
        RemovalRefusal::NotTheCheckout { folder } => AlertWords::new(
            t!("error-not-the-checkout-title"),
            t!("error-not-the-checkout-message", path = text(folder)),
        ),
        RemovalRefusal::HoldsWorktree { folder, inner } => AlertWords::new(
            t!("error-holds-other-work-title"),
            t!(
                "error-holds-worktree-message",
                path = text(folder),
                inner = text(inner)
            ),
        ),
        RemovalRefusal::HoldsSubmoduleWork { folder } => AlertWords::new(
            t!("error-holds-other-work-title"),
            t!("error-holds-submodules-message", path = text(folder)),
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use multishell_core::store::ReadFailure;

    use super::*;

    fn unreadable() -> ReadFailure {
        ReadFailure::Read(io::Error::other("no permission"))
    }

    #[test]
    fn a_state_file_moved_aside_is_named_by_its_backup_and_one_left_by_its_path() {
        let moved = state_not_loaded(&LoadError::Unreadable {
            backup: "/state/state.broken.json".into(),
            failure: unreadable(),
        });
        let left = state_not_loaded(&LoadError::Unmovable {
            path: "/state/state.json".into(),
            failure: unreadable(),
        });
        assert_eq!(moved.title, "Saved state could not be read");
        assert!(
            moved
                .message
                .starts_with("It was moved to state.broken.json"),
            "{}",
            moved.message
        );
        assert!(left.message.contains("still at /state/state.json"));
        assert!(left.message.ends_with("no permission"));
    }

    #[test]
    fn a_link_away_at_launch_and_one_gone_later_each_say_what_saving_does() {
        let (link, target) = ("/state".into(), "/Volumes/dots".into());
        let away = state_not_loaded(&LoadError::DanglingLink { link, target });
        let (link, target) = ("/state".into(), "/Volumes/dots".into());
        let gone = SaveError::GoneLinkTarget { link, target };
        let gone = state_not_saved(&gone, Path::new("/state/state.json"));
        assert!(away.message.contains("saves nothing through the link"));
        assert_eq!(gone.title, "State is not being saved");
        assert!(gone.message.contains("/Volumes/dots, which has gone"));
    }

    #[test]
    fn a_taken_socket_is_another_copy_and_any_other_failure_says_the_call() {
        let failure = |kind| {
            socket_not_served(&SocketFailure {
                kind,
                path: "/state/socket".into(),
            })
        };
        let denied = SocketFailureKind::System {
            operation: "bind",
            errno: 13,
        };
        assert_eq!(
            failure(SocketFailureKind::InUse).title,
            "Another Multishell is running"
        );
        assert_eq!(
            failure(denied).message,
            "Could not listen on the socket: bind on /state/socket was refused: \
             Permission denied (13)"
        );
    }

    #[test]
    fn an_add_refused_over_head_says_the_repository_has_no_commits() {
        let refused = |said: &str| {
            let failure = RequestFailure::Git(said.to_owned());
            worktree_not_added(&ClientError::Refused(failure), None)
        };
        for said in [
            "fatal: invalid reference: HEAD",
            "fatal: not a valid object name: 'HEAD'",
        ] {
            assert_eq!(refused(said).title, "This repository has no commits yet");
        }
        assert_eq!(
            refused("fatal: disk full"),
            AlertWords::new("Worktree not created".into(), "fatal: disk full".into())
        );
    }

    #[test]
    fn a_removal_refused_over_held_work_says_what_to_do_about_it() {
        let refused = |refusal| {
            let failure = RequestFailure::NotRemoved(refusal);
            worktree_not_removed(&ClientError::Refused(failure), None)
        };
        let held = refused(RemovalRefusal::HoldsWorktree {
            folder: "/trees/a".into(),
            inner: "/trees/a/b".into(),
        });
        let kept = refused(RemovalRefusal::DirectoryKept {
            folder: "/trees/a".into(),
            said: None,
        });
        assert_eq!(held.title, "Worktree not removed: it holds other work");
        assert!(held.message.contains("git worktree move"));
        assert_eq!(kept.message, "/trees/a\n\nThe directory is still there.");
    }
}
