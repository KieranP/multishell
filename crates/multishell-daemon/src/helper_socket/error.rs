use std::fmt;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use multishell_core::shared::system_words::system_words;
use rustix::io::Errno;

/// A failed socket call, with the operation and errno so the alert can say
/// what happened rather than "socket error".
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", self.describe())]
pub struct SocketFailure {
    pub kind: SocketFailureKind,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SocketFailureKind {
    /// Another process holds the socket's claim or answered on the socket: a
    /// second instance of the app.
    InUse,
    /// `sun_path` holds 104 bytes on macOS and 108 on Linux; a state directory
    /// under a long home path can exceed it.
    PathTooLong,
    System {
        operation: &'static str,
        errno: i32,
    },
}

impl SocketFailure {
    pub(crate) fn new(kind: SocketFailureKind, path: impl Into<PathBuf>) -> Self {
        Self {
            kind,
            path: path.into(),
        }
    }

    pub(crate) fn from_io(
        operation: &'static str,
        error: &io::Error,
        path: impl Into<PathBuf>,
    ) -> Self {
        let errno = error.raw_os_error().unwrap_or(libc::EIO);
        Self::new(SocketFailureKind::System { operation, errno }, path)
    }

    fn describe(&self) -> String {
        let path = self.path.display();
        match &self.kind {
            SocketFailureKind::PathTooLong => {
                format!("{path} is too long for a Unix socket address.")
            }
            SocketFailureKind::InUse => format!("another process is already listening on {path}."),
            SocketFailureKind::System { operation, errno } => {
                let reason = system_reason(*errno);
                format!("{operation} on {path} failed: {reason} ({errno})")
            }
        }
    }
}

/// The system's words for `errno`, without the `(os error 2)` std adds.
pub fn system_reason(errno: i32) -> String {
    system_words(&io::Error::from_raw_os_error(errno))
}

/// A request whose answer did not come back in time. Only the helper asks,
/// so no alert in the app words it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub struct SocketNoAnswer {
    pub path: PathBuf,
    pub timeout: Duration,
}

impl fmt::Display for SocketNoAnswer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Seconds with the fraction kept and no trailing zeros: 300 ms reads `0.3`.
        write!(
            formatter,
            "no answer on {} within {} seconds",
            self.path.display(),
            self.timeout.as_secs_f64()
        )
    }
}

/// What a client call can end in besides its answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SocketError {
    #[error(transparent)]
    Failure(#[from] SocketFailure),
    #[error(transparent)]
    NoAnswer(#[from] SocketNoAnswer),
}

impl SocketError {
    /// Any other failure to connect, as in a sandbox that blocks Unix sockets, may
    /// have the app still up behind it.
    pub fn is_nobody_listening(&self) -> bool {
        matches!(self.system_error(), Some(Errno::NOENT | Errno::CONNREFUSED))
    }

    /// As an app on its way out may do before it has answered.
    pub fn is_hang_up(&self) -> bool {
        matches!(self.system_error(), Some(Errno::PIPE | Errno::CONNRESET))
    }

    fn system_error(&self) -> Option<Errno> {
        match self {
            SocketError::Failure(SocketFailure {
                kind: SocketFailureKind::System { errno, .. },
                ..
            }) => Some(Errno::from_raw_os_error(*errno)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timeout_under_a_second_is_said_in_its_fraction_not_as_zero() {
        let failure = SocketNoAnswer {
            path: "/s".into(),
            timeout: Duration::from_millis(300),
        };
        assert_eq!(failure.to_string(), "no answer on /s within 0.3 seconds");
    }

    #[test]
    fn a_failed_call_is_said_with_its_path_reason_and_errno() {
        let failure = SocketFailure::new(
            SocketFailureKind::System {
                operation: "connect",
                errno: libc::ENOENT,
            },
            "/s",
        );
        assert_eq!(
            failure.to_string(),
            format!(
                "connect on /s failed: No such file or directory ({})",
                libc::ENOENT
            )
        );
    }

    #[test]
    fn a_whole_timeout_is_said_without_a_fraction() {
        let failure = SocketNoAnswer {
            path: "/s".into(),
            timeout: Duration::from_secs(30),
        };
        assert_eq!(failure.to_string(), "no answer on /s within 30 seconds");
    }
}
