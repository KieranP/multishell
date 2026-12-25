//! The search for the services' tools, made now and then so one installed later
//! is found, and what follows when another is.

use std::path::PathBuf;

use multishell_daemon::LoginEnvironment;

use super::{Finished, ReadPlace, ServiceWatch};
use crate::circleci;
use crate::installed_tools::InstalledTools;

impl ServiceWatch {
    pub(super) fn find_tools(&mut self) {
        if self.is_finding_tools || self.projects.is_empty() {
            return;
        }
        self.is_finding_tools = true;
        let (environment, finished) = (self.environment.clone(), self.finished.clone());
        tokio::spawn(async move {
            let environment = match environment {
                Some(environment) => environment,
                None => LoginEnvironment::of_this_host().await,
            };
            let finding = tokio::task::spawn_blocking(move || InstalledTools::find(environment));
            let found = finding.await.unwrap_or_default();
            let _watch_ended = finished.send(Finished::Tools(found));
        });
    }

    pub(super) fn take_tools(&mut self, found: InstalledTools) {
        self.is_finding_tools = false;
        let is_any_other = self.tools.replace_with(found);
        self.check_circleci();
        if !is_any_other {
            return;
        }
        let folders: Vec<PathBuf> = self.projects.keys().cloned().collect();
        for folder in &folders {
            if let Some(watch) = self.projects.get_mut(folder) {
                self.last_generation += 1;
                watch.generation = self.last_generation;
                // The last read asked the other tool alone, so the new one is due.
                watch.asked_at = None;
            }
            self.drop_answers_without_a_tool(folder);
        }
        self.poll();
    }

    /// Passed over until its version says it can read: a cold `circleci
    /// version` takes seconds, which the pull requests do not wait for.
    pub(super) fn check_circleci(&self) {
        let Some((tool, executable)) = self.tools.unchecked_circleci() else {
            return;
        };
        let finished = self.finished.clone();
        tokio::spawn(async move {
            let can_read = circleci::can_read(&tool).await;
            let _watch_ended = finished.send(Finished::CircleCiCheck {
                executable,
                can_read,
            });
        });
    }

    /// Found able to read, its runs are read at once; the pull requests too
    /// where none answered yet and no read is asking for them.
    pub(super) fn take_circleci_check(&mut self, executable: PathBuf, can_read: bool) {
        if !self.tools.record_check(executable, can_read) {
            return;
        }
        let folders: Vec<PathBuf> = self.projects.keys().cloned().collect();
        for folder in &folders {
            self.report(folder);
        }
        let in_view: Vec<(PathBuf, bool)> = self
            .projects
            .iter()
            .filter(|(_, it)| it.is_in_view() && !it.came_to_front)
            .map(|(folder, it)| {
                let pull_requests = it.answers.pull_requests.as_ref();
                let has_answered = pull_requests.is_some_and(|it| it.answered_at.is_some());
                (folder.clone(), !has_answered && !it.is_reading)
            })
            .collect();
        for (folder, reads_pull_requests) in in_view {
            self.read(&folder, reads_pull_requests, ReadPlace::InTurn);
        }
    }
}
