//! Merges and auto-merges called off: each sent once, and numbered so that a
//! list read begun after one is known from one begun before. See
//! Docs/develop/rust-services.md.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::sync::watch;

use super::blocking;
use super::github::merging::{self, WriteAnswer};
use super::installed_tools::InstalledTools;
use super::pull_request_merge::{MergeOptions, PullRequestWrite, PullRequestWriteEnd, WriteNumber};
use super::readings::ServiceReadFailure;
use crate::login_environment::LoginEnvironment;

/// One killed after GitHub took it would read as no answer.
const WRITE_TIMEOUT: Duration = Duration::from_secs(120);

/// The host's, every connection's alike: the app that sent a merge may have
/// gone and come back while `gh` still runs.
#[derive(Clone)]
pub(crate) struct PullRequestWrites {
    ledger: Arc<Mutex<Ledger>>,
    ends: Arc<watch::Sender<()>>,
}

struct Ledger {
    last_number: WriteNumber,
    under_way: Vec<PendingWrite>,
    last_ended: HashMap<PathBuf, WriteNumber>,
}

#[derive(Clone, PartialEq, Eq)]
struct PendingWrite {
    project: PathBuf,
    page: String,
}

impl Default for PullRequestWrites {
    /// Numbered from the clock, so a daemon started again counts on past the last.
    fn default() -> PullRequestWrites {
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let ledger = Ledger {
            last_number: since_epoch.as_millis().try_into().unwrap_or_default(),
            under_way: Vec::new(),
            last_ended: HashMap::new(),
        };
        PullRequestWrites {
            ledger: Arc::new(Mutex::new(ledger)),
            ends: Arc::new(watch::Sender::new(())),
        }
    }
}

impl PullRequestWrites {
    fn ledger(&self) -> MutexGuard<'_, Ledger> {
        self.ledger.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `None` while another of the same pull request has no answer.
    fn begin(&self, project: &Path, page: &str) -> Option<WriteUnderWay> {
        let write = PendingWrite {
            project: project.to_path_buf(),
            page: page.to_owned(),
        };
        let mut ledger = self.ledger();
        if ledger.under_way.iter().any(|it| it.page == page) {
            return None;
        }
        ledger.under_way.push(write.clone());
        Some(WriteUnderWay {
            writes: self.clone(),
            write,
            ended: None,
        })
    }

    /// Past every number so far, for a watch whose reads all begin after it.
    pub(super) fn next_number(&self) -> WriteNumber {
        self.ledger().next_number()
    }

    /// The last of the project's a list read begun now is sure to show; `None`
    /// while one is under way, which it may miss.
    pub(super) fn shown_by_read_begun_now(&self, project: &Path) -> Option<WriteNumber> {
        let ledger = self.ledger();
        let is_any_under_way = ledger.under_way.iter().any(|it| it.project == project);
        (!is_any_under_way).then(|| ledger.last_ended.get(project).copied().unwrap_or_default())
    }

    pub(super) fn last_ended(&self, project: &Path) -> Option<WriteNumber> {
        self.ledger().last_ended.get(project).copied()
    }

    /// Changes as each write ends, refused ones too.
    pub(super) fn ends(&self) -> watch::Receiver<()> {
        self.ends.subscribe()
    }
}

impl Ledger {
    fn next_number(&mut self) -> WriteNumber {
        self.last_number += 1;
        self.last_number
    }
}

/// Ends when dropped too, or a write whose task died would refuse every later one.
struct WriteUnderWay {
    writes: PullRequestWrites,
    write: PendingWrite,
    ended: Option<WriteNumber>,
}

impl WriteUnderWay {
    fn end(&mut self) -> WriteNumber {
        if let Some(number) = self.ended {
            return number;
        }
        let number = {
            let mut ledger = self.writes.ledger();
            ledger.under_way.retain(|it| *it != self.write);
            let number = ledger.next_number();
            ledger.last_ended.insert(self.write.project.clone(), number);
            number
        };
        self.ended = Some(number);
        self.writes.ends.send_replace(());
        number
    }
}

impl Drop for WriteUnderWay {
    fn drop(&mut self) {
        self.end();
    }
}

pub(crate) async fn read_merge_options(
    project: &Path,
    page: &str,
    number: u64,
    environment: Arc<LoginEnvironment>,
) -> Result<MergeOptions, ServiceReadFailure> {
    let tools = blocking(|| InstalledTools::find(environment)).await?;
    let gh = tools.gh().ok_or(ServiceReadFailure::NotRun)?;
    merging::merge_options(gh, project, page, number).await
}

pub(crate) async fn write_to_pull_request(
    writes: &PullRequestWrites,
    project: &Path,
    page: &str,
    write: &PullRequestWrite,
    environment: Arc<LoginEnvironment>,
) -> PullRequestWriteEnd {
    write_within(WRITE_TIMEOUT, writes, project, page, write, environment).await
}

async fn write_within(
    bound: Duration,
    writes: &PullRequestWrites,
    project: &Path,
    page: &str,
    write: &PullRequestWrite,
    environment: Arc<LoginEnvironment>,
) -> PullRequestWriteEnd {
    let Some(mut under_way) = writes.begin(project, page) else {
        return PullRequestWriteEnd::AlreadyUnderWay;
    };
    let answer = match blocking(|| InstalledTools::find(environment)).await {
        Ok(tools) => match tools.gh() {
            Some(gh) => merging::write(gh, project, page, write, bound).await,
            None => WriteAnswer::Refused(ServiceReadFailure::NotRun),
        },
        Err(failure) => WriteAnswer::Refused(failure),
    };
    let number = under_way.end();
    match answer {
        WriteAnswer::Accepted => PullRequestWriteEnd::Accepted(number),
        WriteAnswer::Refused(failure) => PullRequestWriteEnd::Refused(failure),
        WriteAnswer::Unanswered => PullRequestWriteEnd::Unanswered(number),
    }
}

#[cfg(test)]
mod tests;
