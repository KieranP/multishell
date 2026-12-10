use std::fmt;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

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

    /// The failure of `operation`, read from errno.
    pub(crate) fn last_os_error(operation: &'static str, path: impl Into<PathBuf>) -> Self {
        Self::from_io(operation, &io::Error::last_os_error(), path)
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
                // Swift's helper wrote strerror then `(2)`, where std writes `(os error 2)`.
                let error = io::Error::from_raw_os_error(*errno).to_string();
                let reason = error
                    .strip_suffix(&format!(" (os error {errno})"))
                    .unwrap_or(&error);
                format!("{operation} on {path} failed: {reason} ({errno})")
            }
        }
    }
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
    fn a_failed_call_names_its_errno_as_swifts_helper_did() {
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
