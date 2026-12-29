//! The way into the watch from outside: what it starts with, and what it is told.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use multishell_daemon::{CheckedOutBranches, LoginEnvironment};
use tokio::sync::{mpsc, oneshot, watch};

use super::ServiceWatch;
use crate::checkouts::Repositories;
use crate::pull_request_writes::PullRequestWrites;
use crate::service_order::{ServiceEvent, ServiceOrder};
use crate::stand_in::ServiceStandIn;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ServicePace {
    pub(super) tick: Duration,
    /// The longest anything happening on the service waits to be seen.
    pub(super) poll: Duration,
    /// Where a shown run is under way, its end being the news.
    pub(super) under_way: Duration,
    /// Since the last read, on a return to the front.
    pub(super) activation: Duration,
    /// A burst of upstream moves becomes one read.
    pub(super) settle: Duration,
}

impl ServicePace {
    pub(super) const STANDARD: ServicePace = ServicePace {
        tick: Duration::from_secs(5),
        poll: Duration::from_secs(120),
        under_way: Duration::from_secs(60),
        activation: Duration::from_secs(30),
        settle: Duration::from_millis(250),
    };

    /// Between two reads of what a page shows of one run, or of its checks.
    pub(super) fn page_interval(&self, is_under_way: bool) -> Duration {
        match is_under_way {
            true => self.under_way,
            false => self.poll,
        }
    }
}

pub(crate) struct ServiceWatchSetup {
    /// `None` for this machine's own login shell's.
    pub(crate) environment: Option<watch::Receiver<Arc<LoginEnvironment>>>,
    pub(crate) pace: ServicePace,
    pub(crate) writes: PullRequestWrites,
}

impl Default for ServiceWatchSetup {
    fn default() -> ServiceWatchSetup {
        ServiceWatchSetup {
            environment: None,
            pace: ServicePace::STANDARD,
            writes: PullRequestWrites::default(),
        }
    }
}

pub(super) enum Command {
    Order(ServiceOrder),
    /// `None` where git could not read the refs.
    Scanned {
        project: PathBuf,
        branches: Option<CheckedOutBranches>,
        follows_fetch: bool,
    },
    LookForToolsAgain,
    StandIn {
        stand_in: Option<Arc<ServiceStandIn>>,
        reply: oneshot::Sender<()>,
    },
}

/// Dropped with its last clone, the watch ends.
#[derive(Clone)]
pub(crate) struct ServiceWatchHandle(mpsc::UnboundedSender<Command>);

impl ServiceWatchHandle {
    pub(crate) fn start(
        repositories: Repositories,
        events: mpsc::Sender<ServiceEvent>,
        setup: ServiceWatchSetup,
    ) -> ServiceWatchHandle {
        let (commands, received) = mpsc::unbounded_channel();
        ServiceWatch::start(repositories, events, setup, received);
        ServiceWatchHandle(commands)
    }

    pub(crate) fn order(&self, order: ServiceOrder) {
        let _watch_ended = self.0.send(Command::Order(order));
    }

    /// One that follows a fetch is followed by a read, whether or not it moved a branch.
    pub(crate) fn scanned(
        &self,
        project: PathBuf,
        branches: Option<CheckedOutBranches>,
        follows_fetch: bool,
    ) {
        let _watch_ended = self.0.send(Command::Scanned {
            project,
            branches,
            follows_fetch,
        });
    }

    /// The login shell was asked again, so what the tools run with may be another.
    pub(crate) fn look_for_tools_again(&self) {
        let _watch_ended = self.0.send(Command::LookForToolsAgain);
    }

    /// A stand-in for both tools, or the tools back; `reply` comes once what is
    /// in view was read again and its events sent, whether the app is in front or not.
    pub(crate) fn stand_in(
        &self,
        stand_in: Option<Arc<ServiceStandIn>>,
        reply: oneshot::Sender<()>,
    ) {
        let _watch_ended = self.0.send(Command::StandIn { stand_in, reply });
    }
}
