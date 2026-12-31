//! The search for the services' tools, made now and then so one installed later
//! is found, and what follows when another is.

use std::path::PathBuf;

use multishell_daemon::LoginEnvironment;

use super::{Finished, ReadPlace, ServiceWatch};
use crate::blocking_work::on_blocking_thread;
use crate::circleci;
use crate::installed_tools::InstalledTools;
use crate::project_read::ReadScope;
use crate::service_order::ServiceEvent;

impl ServiceWatch {
    /// A `circleci` too old is asked for its version again too, as a shim is
    /// upgraded behind one path.
    pub(super) fn find_tools(&mut self) {
        self.tools.forget_too_old();
        self.search_for_tools();
    }

    pub(super) fn look_for_tools_again(&mut self) {
        self.is_search_outdated = self.is_finding_tools;
        self.search_for_tools();
    }

    fn search_for_tools(&mut self) {
        if self.is_finding_tools || self.projects.is_empty() {
            return;
        }
        self.is_finding_tools = true;
        let environment = self.environment.as_ref().map(|it| it.borrow().clone());
        let finished = self.finished.clone();
        tokio::spawn(async move {
            let environment = match environment {
                Some(environment) => environment,
                None => LoginEnvironment::of_this_host().await,
            };
            let finding = on_blocking_thread(move || InstalledTools::find(environment));
            let found = finding.await.unwrap_or_default();
            let _watch_ended = finished.send(Finished::Tools(found));
        });
    }

    pub(super) fn tell_of_tools(&mut self) {
        let tools = self.tools.abilities();
        if std::mem::replace(&mut self.told_tools, tools) != tools {
            self.outbox.push(ServiceEvent::Tools(tools));
        }
    }

    pub(super) fn take_tools(&mut self, found: InstalledTools) {
        self.is_finding_tools = false;
        if std::mem::take(&mut self.is_search_outdated) {
            self.search_for_tools();
            return;
        }
        let is_any_other = self.tools.replace_with(found);
        self.check_circleci();
        if !is_any_other {
            return;
        }
        let folders: Vec<PathBuf> = self.projects.keys().cloned().collect();
        for folder in &folders {
            if let Some(watch) = self.projects.get_mut(folder) {
                watch.generation = self.generations.take_next();
                // The last read asked without these tools or this login.
                watch.asked_at = None;
            }
            self.drop_answers_without_a_tool(folder);
        }
        self.poll();
    }

    /// Passed over until its version says it can read: a cold `circleci
    /// version` takes seconds, which the pull requests do not wait for.
    pub(super) fn check_circleci(&mut self) {
        let Some((tool, executable)) = self.tools.unchecked_circleci() else {
            return;
        };
        if self.circleci_being_checked.as_ref() == Some(&executable) {
            return;
        }
        self.circleci_being_checked = Some(executable.clone());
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
        if self.circleci_being_checked.as_ref() == Some(&executable) {
            self.circleci_being_checked = None;
        }
        if !self.tools.record_check(executable, can_read) {
            return;
        }
        let in_view: Vec<(PathBuf, ReadScope)> = self
            .projects
            .iter()
            .filter(|(_, it)| it.is_in_view() && !it.came_to_front)
            .map(|(folder, it)| {
                let pull_requests = it.answers.pull_requests.as_ref();
                let has_answered = pull_requests.is_some_and(|it| it.answered_at.is_some());
                let scope = match has_answered || it.is_reading {
                    true => ReadScope::CiRuns,
                    false => ReadScope::PullRequestsAndCiRuns,
                };
                (folder.clone(), scope)
            })
            .collect();
        for (folder, scope) in in_view {
            self.read(&folder, scope, ReadPlace::InTurn);
        }
    }
}
