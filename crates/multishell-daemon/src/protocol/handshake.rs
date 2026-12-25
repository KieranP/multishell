use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Raised whenever a frame or message changes shape, so an app and a daemon
/// from different builds stop at the handshake rather than misreading.
const PROTOCOL_VERSION: u32 = 87;

/// The first frame each side sends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Hello {
    pub(crate) protocol: u32,
    /// The daemon's build, so an app can offer to install its own on a host.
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
            version: env!("CARGO_PKG_VERSION").to_owned(),
            home: dirs::home_dir(),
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
            home: None,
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
