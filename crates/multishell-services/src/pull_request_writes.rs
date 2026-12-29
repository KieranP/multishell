//! Merges and auto-merges called off: each sent once, and numbered so that a list read begun after
//! one is known from one begun before. See docs/develop/services.md.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::sync::watch;

use super::checkouts::MachineFolder;
use super::github::merging::{self, WriteAnswer};
use super::installed_tools::ToolSource;
use super::pull_request_merge::{MergeOptions, PullRequestWrite, PullRequestWriteEnd, WriteNumber};
use super::readings::ServiceReadFailure;

/// One killed after GitHub took it would read as no answer.
const WRITE_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Clone, Default)]
pub(super) struct PullRequestWrites {
    ledger: Arc<Mutex<Ledger>>,
    ends: Arc<watch::Sender<()>>,
}

#[derive(Default)]
struct Ledger {
    last_number: WriteNumber,
    under_way: Vec<PendingWrite>,
    last_ended: HashMap<PathBuf, WriteNumber>,
}

#[derive(Clone, PartialEq, Eq)]
struct PendingWrite {
    project: PathBuf,
    pull_request_url: String,
}

impl PullRequestWrites {
    fn ledger(&self) -> MutexGuard<'_, Ledger> {
        self.ledger.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `None` while another of the same pull request has no answer.
    fn begin(&self, project: &Path, pull_request_url: &str) -> Option<WriteUnderWay> {
        let write = PendingWrite {
            project: project.to_path_buf(),
            pull_request_url: pull_request_url.to_owned(),
        };
        let mut ledger = self.ledger();
        if ledger
            .under_way
            .iter()
            .any(|it| it.pull_request_url == pull_request_url)
        {
            return None;
        }
        ledger.under_way.push(write.clone());
        Some(WriteUnderWay {
            writes: self.clone(),
            write,
            ended: None,
        })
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

pub(super) async fn read_merge_options(
    runs_in: &Path,
    pull_request_url: &str,
    tools: ToolSource,
) -> Result<MergeOptions, ServiceReadFailure> {
    let gh = tools.gh().await?;
    merging::merge_options(&gh, runs_in, pull_request_url).await
}

pub(super) async fn write_to_pull_request(
    writes: &PullRequestWrites,
    project: &MachineFolder,
    pull_request_url: &str,
    write: &PullRequestWrite,
    tools: ToolSource,
) -> PullRequestWriteEnd {
    write_within(
        WRITE_TIMEOUT,
        writes,
        project,
        pull_request_url,
        write,
        tools,
    )
    .await
}

async fn write_within(
    bound: Duration,
    writes: &PullRequestWrites,
    project: &MachineFolder,
    pull_request_url: &str,
    write: &PullRequestWrite,
    tools: ToolSource,
) -> PullRequestWriteEnd {
    let Some(mut under_way) = writes.begin(&project.folder, pull_request_url) else {
        return PullRequestWriteEnd::AlreadyUnderWay;
    };
    let answer = match tools.gh().await {
        Ok(gh) => {
            merging::write(&gh, project.runs_tools_in(), pull_request_url, write, bound).await
        }
        Err(failure) => WriteAnswer::NotSent(failure),
    };
    let number = under_way.end();
    match answer {
        WriteAnswer::Accepted => PullRequestWriteEnd::Accepted(number),
        WriteAnswer::Refused { said, status } => PullRequestWriteEnd::Refused { said, status },
        WriteAnswer::NotSent(failure) => PullRequestWriteEnd::NotSent(failure),
        WriteAnswer::Unanswered => PullRequestWriteEnd::Unanswered(number),
    }
}

#[cfg(test)]
mod tests;
