use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tokio::io::AsyncRead;

use super::frame::{Frame, FrameError, read_frame};

/// Raised whenever a frame or message changes shape, so an app and a daemon
/// from different builds stop at the handshake rather than misreading.
const PROTOCOL_VERSION: u32 = 90;
/// Raised with what session_messages_tests.rs pins or what a snapshot holds, and only then: such an
/// update leaves behind the shells an earlier build runs. See docs/develop/daemon/other-builds.md.
const SESSION_PROTOCOL_VERSION: u32 = 1;

/// The first frame each side sends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Hello {
    pub(crate) protocol: u32,
    /// Zero from a build that knew of none.
    #[serde(default)]
    pub(crate) session_protocol: u32,
    /// Another build's daemon, asking for its own app of this daemon's sessions alone.
    #[serde(default)]
    pub(crate) is_from_a_daemon: bool,
    /// Read by nothing, but an earlier build's daemon takes no hello without it.
    pub(crate) version: String,
    /// Where `~` leads on the peer's machine, which for a host is not this one.
    #[serde(default, with = "multishell_core::shared::wire_path::option")]
    pub(crate) home: Option<PathBuf>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum HandshakeError {
    #[error("the peer speaks protocol {theirs}, this build {ours}")]
    VersionMismatch { ours: u32, theirs: u32 },
    #[error("the peer's first frame was not a hello")]
    NoHello,
}

impl Hello {
    pub(crate) fn ours() -> Hello {
        Hello {
            protocol: PROTOCOL_VERSION,
            session_protocol: SESSION_PROTOCOL_VERSION,
            is_from_a_daemon: false,
            version: env!("CARGO_PKG_VERSION").to_owned(),
            home: dirs::home_dir(),
        }
    }

    pub(crate) fn to_another_daemon() -> Hello {
        Hello {
            is_from_a_daemon: true,
            ..Hello::ours()
        }
    }

    pub(crate) fn check(&self) -> Result<(), HandshakeError> {
        if self.protocol == PROTOCOL_VERSION {
            Ok(())
        } else {
            Err(HandshakeError::VersionMismatch {
                ours: PROTOCOL_VERSION,
                theirs: self.protocol,
            })
        }
    }

    /// Enough for a peer that asks of sessions alone, as the daemon of another build does.
    pub(crate) fn check_for_sessions(&self) -> Result<(), HandshakeError> {
        if self.session_protocol == SESSION_PROTOCOL_VERSION {
            return Ok(());
        }
        self.check()
    }
}

/// A peer's first frame.
pub(crate) async fn read_hello(
    reader: &mut (impl AsyncRead + Unpin),
) -> Result<Result<Hello, HandshakeError>, FrameError> {
    Ok(match read_frame(reader).await? {
        Some(Frame::Hello(hello)) => Ok(hello),
        _ => Err(HandshakeError::NoHello),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hello_from_this_build_passes_and_another_protocol_is_refused() {
        assert_eq!(Hello::ours().check(), Ok(()));
        let other = Hello {
            protocol: PROTOCOL_VERSION + 1,
            version: "9.9.9".to_owned(),
            ..Hello::ours()
        };
        assert_eq!(
            other.check(),
            Err(HandshakeError::VersionMismatch {
                ours: PROTOCOL_VERSION,
                theirs: PROTOCOL_VERSION + 1
            })
        );
    }
}
