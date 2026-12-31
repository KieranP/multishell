//! What an alert says of a failure the state file, the daemon, git or the
//! system reports.

use std::io;
use std::path::Path;

use multishell_core::model::port_block::HIGHEST_PORT;
use multishell_core::shared::path_id::file_name;
use multishell_core::shared::system_words::{system_reason, system_sentence};
use multishell_core::store::{LoadError, SaveError};
use multishell_daemon::control::ControlRefusal;
use multishell_daemon::helper_socket::{SocketFailure, SocketFailureKind};
use multishell_daemon::worktrees::RemovalRefusal;
use multishell_daemon::{ClientError, LaunchFileFailure, RequestFailure};
use multishell_git::GitRefusal;
use multishell_platform::{CommandFailure, OpenFailure};
use multishell_subprocess::program_exit::ProgramExit;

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
    pub(crate) fn new(title: String, message: String) -> AlertWords {
        AlertWords { title, message }
    }

    fn path_and_cause(title: String, path: &Path, cause: &str) -> AlertWords {
        AlertWords::new(title, format!("{}\n\n{cause}", path.display()))
    }
}

/// `reason` in ssh's or the host's own words, where either said why.
pub(crate) fn host_unreachable(host: &str, reason: String) -> AlertWords {
    AlertWords::new(t!("error-host-unreachable-title", host = host), reason)
}

/// What a click would raise an alert over, answered in its words and none raised.
impl From<AlertWords> for ControlRefusal {
    fn from(AlertWords { title, message }: AlertWords) -> ControlRefusal {
        ControlRefusal::Alert { title, message }
    }
}

pub(crate) fn how_it_exited(exit: ProgramExit) -> String {
    match exit {
        ProgramExit::Code(status) => t!("error-exit-status", status = status),
        ProgramExit::Signal(_) => t!("error-ended-by-signal"),
    }
}

/// As `how_it_exited`, without the full stop.
pub(crate) fn ending_of(exit: ProgramExit) -> String {
    match exit {
        ProgramExit::Code(status) => t!("hook-exited-with-status", status = status),
        ProgramExit::Signal(_) => t!("ended-by-signal"),
    }
}

/// `ending` without its full stop.
pub(crate) fn said_then_ending(said: &str, ending: String) -> String {
    match said {
        "" => t!("hook-printed-nothing", ending = ending),
        said => t!("hook-said-then-ending", said = said, ending = ending),
    }
}

/// For an alert whose title names no command: what the program printed, then how it ended.
pub(crate) fn said_then_status(said: &str, status: i32) -> String {
    said_then_ending(said, ending_of(ProgramExit::Code(status)))
}

pub(crate) fn refusal_then_status(refusal: &GitRefusal) -> String {
    match refusal {
        GitRefusal::Ended { said, exit, .. } => said_then_ending(said, ending_of(*exit)),
        GitRefusal::Unanswered(reason) => reason.clone(),
    }
}

pub(crate) fn failure_then_status(error: &ClientError) -> String {
    match error {
        ClientError::Refused(RequestFailure::Git(refusal)) => refusal_then_status(refusal),
        error => error.to_string(),
    }
}

/// For an alert whose title names the command: how it ended only where it said nothing.
fn refusal_or_status(refusal: &GitRefusal) -> String {
    match refusal {
        GitRefusal::Ended { said, exit, .. } if said.is_empty() => how_it_exited(*exit),
        GitRefusal::Ended { said, .. } => said.clone(),
        GitRefusal::Unanswered(reason) => reason.clone(),
    }
}

pub(crate) fn failure_or_status(error: &ClientError) -> String {
    match error {
        ClientError::Refused(RequestFailure::Git(refusal)) => refusal_or_status(refusal),
        error => error.to_string(),
    }
}

pub(crate) fn command_failure_words(failure: CommandFailure) -> String {
    match failure {
        CommandFailure::Said(words) => words,
        CommandFailure::NotStarted(errno) => system_sentence(&io::Error::from_raw_os_error(errno)),
        CommandFailure::Ended(exit) => how_it_exited(exit),
    }
}

/// `no_application` says that none is set for what was opened.
pub(crate) fn open_failure_words(failure: OpenFailure, no_application: String) -> String {
    match failure {
        OpenFailure::NoApplication => no_application,
        OpenFailure::Command(failure) => command_failure_words(failure),
    }
}

pub(crate) fn state_not_loaded(error: &LoadError) -> AlertWords {
    let message = match error {
        LoadError::Unreadable { backup, failure } => {
            t!(
                "error-unreadable-state-message",
                backup = file_name(backup),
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
        SaveError::DanglingLink { link, target } => AlertWords::new(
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
            AlertWords::path_and_cause(title, state_file, &system_sentence(error))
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
    something_went_wrong(t!("error-terminal-not-started-message", reason = reason))
}

pub(crate) fn launch_file_not_written(failure: &LaunchFileFailure) -> AlertWords {
    AlertWords::path_and_cause(
        t!("error-something-went-wrong"),
        &failure.path,
        &system_sentence(&failure.error),
    )
}

pub(crate) fn note_not_written(error: &impl std::fmt::Display) -> AlertWords {
    something_went_wrong(t!(
        "error-note-not-written-message",
        reason = error.to_string()
    ))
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

pub(super) fn link_not_opened(link: &str) -> AlertWords {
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
        ClientError::Refused(RequestFailure::Git(refusal)) if is_over_no_commits(refusal) => {
            AlertWords::new(t!("error-no-commits-title"), t!("error-no-commits-message"))
        }
        ClientError::Refused(RequestFailure::Git(refusal)) => AlertWords::new(
            t!("error-git-worktree-add-failed"),
            refusal_or_status(refusal),
        ),
        error => AlertWords::new(t!("error-worktree-not-created"), error.to_string()),
    }
}

/// The host's daemon carries on with an add no answer can come back from.
pub(crate) fn add_cut_off(host: &str, folder: &Path) -> AlertWords {
    let path = folder.display().to_string();
    connection_dropped(host, t!("error-add-cut-off", path = path))
}

/// As `add_cut_off`, for git's removal of a worktree.
pub(crate) fn removal_cut_off(host: &str, folder: &Path) -> AlertWords {
    let path = folder.display().to_string();
    connection_dropped(host, t!("error-removal-cut-off", path = path))
}

pub(crate) fn branch_deletion_cut_off(host: &str, branch: &str) -> AlertWords {
    connection_dropped(host, t!("error-branch-deletion-cut-off", branch = branch))
}

pub(crate) fn connection_dropped(host: &str, message: String) -> AlertWords {
    AlertWords::new(t!("error-connection-dropped-title", host = host), message)
}

fn is_over_no_commits(refusal: &GitRefusal) -> bool {
    let said = refusal.to_string();
    NO_COMMITS.iter().any(|words| said.contains(words))
}

fn failed_read_title(refusal: &GitRefusal) -> String {
    match refusal {
        GitRefusal::Ended { arguments, .. } => {
            let subcommand = arguments.iter().take(2).cloned().collect::<Vec<_>>();
            let command = format!("git {}", subcommand.join(" "));
            t!("error-command-failed-title", command = command)
        }
        GitRefusal::Unanswered(_) => t!("error-worktree-not-removed"),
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
        RemovalRefusal::Git(refusal) => {
            AlertWords::new(failed_read_title(refusal), refusal_or_status(refusal))
        }
        RemovalRefusal::DirectoryKept { folder, said } => {
            let cause = said
                .clone()
                .unwrap_or_else(|| t!("error-trash-took-nothing"));
            AlertWords::path_and_cause(t!("error-trash-refused"), folder, &cause)
        }
        RemovalRefusal::RecordKept { folder, refusal } => AlertWords::path_and_cause(
            t!("error-forget-refused"),
            folder,
            &refusal_then_status(refusal),
        ),
        RemovalRefusal::StaleRecordKept { record, said } => {
            AlertWords::path_and_cause(t!("error-worktree-not-removed"), record, said)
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
    use multishell_core::store::ReadFailure;

    use super::*;

    fn unreadable() -> ReadFailure {
        ReadFailure::Read(io::Error::other("no permission"))
    }

    fn refusal(arguments: &[&str], said: &str, status: i32) -> GitRefusal {
        refusal_ending(arguments, said, ProgramExit::Code(status))
    }

    fn refusal_ending(arguments: &[&str], said: &str, exit: ProgramExit) -> GitRefusal {
        GitRefusal::Ended {
            arguments: arguments.iter().map(|&it| it.to_owned()).collect(),
            said: said.to_owned(),
            exit,
        }
    }

    #[test]
    fn a_git_a_signal_ended_is_not_given_an_exit_status() {
        let killed = |said: &str| refusal_ending(&["status"], said, ProgramExit::Signal(9));

        assert_eq!(refusal_or_status(&killed("")), "Ended by a signal.");
        assert_eq!(
            refusal_then_status(&killed("")),
            "Ended by a signal and printed nothing."
        );
        assert_eq!(
            refusal_then_status(&killed("reading objects")),
            "reading objects\n\nEnded by a signal."
        );
    }

    #[test]
    fn a_refusal_says_how_git_ended_after_its_words_and_where_it_had_none() {
        let push = ["push", "origin", "feat"];

        let said = refusal_then_status(&refusal(&push, "error: failed to push", 1));
        let silent = refusal_then_status(&refusal(&push, "", 128));
        let unanswered = refusal_then_status(&GitRefusal::Unanswered("out of threads".into()));

        assert_eq!(said, "error: failed to push\n\nExited with status 1.");
        assert_eq!(silent, "Exited with status 128 and printed nothing.");
        assert_eq!(unanswered, "out of threads");
    }

    #[test]
    fn a_git_that_failed_before_a_removal_is_titled_by_its_command_and_one_after_says_its_end() {
        let refused = |refusal| {
            let failure = RequestFailure::NotRemoved(refusal);
            worktree_not_removed(&ClientError::Refused(failure), None)
        };
        let list = ["worktree", "list", "--porcelain", "-z"];

        let read = refused(RemovalRefusal::Git(refusal(&list, "fatal: unsafe", 128)));
        let silent = refused(RemovalRefusal::Git(refusal(&list, "", 128)));
        let unanswered = refused(RemovalRefusal::Git(GitRefusal::Unanswered("no git".into())));
        let kept = refused(RemovalRefusal::RecordKept {
            folder: "/trees/a".into(),
            refusal: refusal(&["worktree", "remove"], "fatal: in use", 128),
        });

        let titled = |message: &str| {
            AlertWords::new("git worktree list failed".to_owned(), message.to_owned())
        };
        assert_eq!(read, titled("fatal: unsafe"));
        assert_eq!(silent, titled("Exit status 128."));
        assert_eq!(unanswered.title, "Worktree not removed");
        assert_eq!(
            kept.message,
            "/trees/a\n\nfatal: in use\n\nExited with status 128."
        );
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
        let gone = SaveError::DanglingLink { link, target };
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
            let failure = RequestFailure::Git(refusal(&["worktree", "add", "/trees/a"], said, 128));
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
            AlertWords::new("git worktree add failed".into(), "fatal: disk full".into())
        );
        assert_eq!(refused("").message, "Exit status 128.");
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
        let stale = refused(RemovalRefusal::StaleRecordKept {
            record: "/repo/.git/worktrees/a".into(),
            said: "Permission denied.".to_owned(),
        });
        assert_eq!(stale.title, "Worktree not removed");
        assert_eq!(
            stale.message,
            "/repo/.git/worktrees/a\n\nPermission denied."
        );
    }
}
