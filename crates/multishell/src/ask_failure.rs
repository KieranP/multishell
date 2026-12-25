//! Why a host gave no answer, for a page, a sheet or an alert that has to say so.

use gpui::App;
use multishell_daemon::{Client, ClientError};

use crate::alert_words::{AlertWords, something_went_wrong};
use crate::hosts::Hosts;
use crate::projects::unreachable_reason;
use crate::words::t;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AskFailure {
    /// Asked again once it is connected.
    HostAway,
    Failed(String),
}

impl AskFailure {
    /// `host` is `None` for this machine, which is never away.
    pub(crate) fn of(host: Option<&str>, error: &ClientError) -> AskFailure {
        match error {
            ClientError::Disconnected if host.is_some() => AskFailure::HostAway,
            _ => AskFailure::Failed(error.to_string()),
        }
    }
}

/// The daemon of `host`, or what an alert says where it cannot be asked now.
pub(crate) fn client_or_alert(host: Option<&str>, cx: &App) -> Result<Client, AlertWords> {
    Hosts::client(host, cx).ok_or_else(|| host_away_alert(host, cx))
}

/// In ssh's or the host's own words where the last try to reach it failed.
pub(crate) fn host_away_alert(host: Option<&str>, cx: &App) -> AlertWords {
    let Some(host) = host else {
        return something_went_wrong(ClientError::Disconnected.to_string());
    };
    AlertWords::new(
        t!("error-host-unreachable-title", host = host),
        unreachable_reason(Some(host), cx).unwrap_or_else(|| t!("error-host-not-connected")),
    )
}
