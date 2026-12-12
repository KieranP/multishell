//! A payload turned into the report the helper sends; see
//! Docs/design/agents/reports-and-hooks.md.

use std::collections::HashMap;

use uuid::Uuid;

use super::event::AgentHookEvent;
use super::integration::{AgentHookIntegration, Resumption};
use super::own_files::claude_transcript;
use super::own_files::claude_worker_metadata::ClaudeWorkerMetadata;
use super::own_files::gemini_settings;
use super::payload::{AgentHookPayload, BackgroundTask};
use crate::control::{ReportedState, SessionStateReport, WorkerPhase, WorkerReport};

/// What a shell is listed as in Claude's Stop.
const SHELL_TASK_TYPE: &str = "shell";

/// The permission prompt's type, which Claude's questions arrive under too.
const PERMISSION_PROMPT_TYPE: &str = "permission_prompt";

/// The pids of the agent's children whose arguments hold a marker, `None` for none.
pub(crate) type FindBackgroundShells<'a> = dyn Fn(&str) -> Option<Vec<i32>> + 'a;

/// What the helper knows besides the payload.
#[derive(Default)]
pub struct HookContext<'a> {
    /// The pane, from `MULTISHELL_PANE_ID`.
    pub session: Option<Uuid>,
    /// Where the pane is, for a payload that does not say.
    pub working_directory: Option<String>,
    pub pid: Option<i32>,
    /// The helper's own, which Gemini's settings are found through.
    pub environment: HashMap<String, String>,
    /// Walks the processes, so it is asked only at a Stop.
    pub find_background_shells: Option<&'a FindBackgroundShells<'a>>,
}

fn true_or_none(claim: bool) -> Option<bool> {
    claim.then_some(true)
}

impl AgentHookIntegration {
    /// What the helper sends for a payload, or nothing where it says nothing.
    pub fn report(
        &self,
        payload: &AgentHookPayload,
        context: &HookContext,
    ) -> Option<SessionStateReport> {
        let event = self.event_for(payload)?;
        let is_stop = event.state == ReportedState::Done;
        let background_shells = (is_stop && payload.background_tasks.is_none())
            .then(|| {
                let find = context.find_background_shells?;
                find(self.background_shell_marker?)
            })
            .flatten();
        let lists_workers_out = is_stop || event.subagent_phase == Some(WorkerPhase::Ended);
        let mut report = SessionStateReport::new(event.state);
        report.session = context.session;
        report.working_directory = payload
            .working_directory
            .clone()
            .or_else(|| context.working_directory.clone());
        report.pid = context.pid;
        report.message.clone_from(&payload.message);
        report.agent_id = Some(self.id.to_owned());
        report.is_silent = true_or_none(event.is_silent);
        report.announces_raised_prompt = true_or_none(event.announces_raised_prompt);
        report.worker = event.worker_change(payload).map(|worker| {
            self.with_metadata(
                self.paused_or_failed_at_its_own_stop(worker, payload),
                payload,
            )
        });
        report.launched = self.launched_task(payload);
        report.killed_task_id = self
            .tool_results_name_background_tasks
            .then(|| payload.killed_task_id.clone())
            .flatten();
        report.starts_turn = true_or_none(event.starts_turn(payload));
        report.starts_session = true_or_none(event.starts_session);
        report.background_shells = background_shells;
        report.resumes_after_workers = true_or_none(is_stop && self.resumes(payload, context));
        report.conversation_id = self
            .subagents_are_conversations
            .then(|| payload.conversation_id.clone())
            .flatten();
        report.workers_out = lists_workers_out
            .then(|| {
                payload
                    .background_tasks
                    .as_deref()
                    .map(|tasks| self.workers(tasks))
            })
            .flatten();
        report.turn_follows = true_or_none(is_stop && self.turn_follows(payload));
        report.asks_question = true_or_none(self.asks_question(payload));
        report.resumable_conversation_id = names_resumable_conversation(event, payload)
            .then(|| payload.conversation_id.clone())
            .flatten();
        report.keeps_background_work = true_or_none(event.keeps_background_work(payload));
        Some(report)
    }

    /// Claude asks its questions through the permission prompt, whose
    /// notification says it needs permission; only the transcript tells them apart.
    fn asks_question(&self, payload: &AgentHookPayload) -> bool {
        if !self.transcript_shows_pending_question
            || payload.notification_type.as_deref() != Some(PERMISSION_PROMPT_TYPE)
        {
            return false;
        }
        payload
            .transcript_path
            .as_deref()
            .is_some_and(claude_transcript::asks_question_at)
    }

    /// Claude stops a worker at every turn end, pauses included, and lists it
    /// until its run returns, so one its stop leaves out failed; see agents/background-work.md.
    fn paused_or_failed_at_its_own_stop(
        &self,
        worker: WorkerReport,
        payload: &AgentHookPayload,
    ) -> WorkerReport {
        let Some(tasks) = payload.background_tasks.as_deref() else {
            return worker;
        };
        if worker.phase != WorkerPhase::Ended {
            return worker;
        }
        let is_still_listed = tasks.iter().any(|task| {
            task.id == worker.id && self.waking_task_types.contains(&task.task_type.as_str())
        });
        if is_still_listed {
            let mut paused = WorkerReport::new(&worker.id, WorkerPhase::Working);
            paused.kind = worker.kind;
            paused.is_paused = Some(true);
            return paused;
        }
        if !self.keeps_worker_metadata_beside_transcript {
            return worker;
        }
        let is_background = payload.transcript_path.as_deref().is_some_and(|path| {
            ClaudeWorkerMetadata::read(&worker.id, path).is_some_and(|it| it.is_background)
        });
        if !is_background {
            return worker;
        }
        let mut failed = WorkerReport::new(&worker.id, WorkerPhase::Ended);
        failed.kind = worker.kind;
        failed.has_failed = Some(true);
        failed
    }

    /// Claude writes the file after a worker's first start, so a start that finds
    /// it is a resume, and the parent arrives with the first tool call.
    fn with_metadata(&self, worker: WorkerReport, payload: &AgentHookPayload) -> WorkerReport {
        if !self.keeps_worker_metadata_beside_transcript || worker.phase == WorkerPhase::Ended {
            return worker;
        }
        let Some(metadata) = payload
            .transcript_path
            .as_deref()
            .and_then(|path| ClaudeWorkerMetadata::read(&worker.id, path))
        else {
            return worker;
        };
        WorkerReport {
            phase: WorkerPhase::Working,
            parent_id: metadata.parent_id,
            name: metadata.name,
            description: metadata.description,
            ..worker
        }
    }

    /// Under the worker whose tool call it was, or the agent's own.
    fn launched_task(&self, payload: &AgentHookPayload) -> Option<WorkerReport> {
        if !self.tool_results_name_background_tasks {
            return None;
        }
        let task = payload.launched_task.as_ref()?;
        let mut worker = WorkerReport::new(&task.id, WorkerPhase::Started);
        worker.kind.clone_from(&task.subagent_type);
        worker.is_background_shell = true_or_none(task.is_shell);
        worker.parent_id.clone_from(&payload.subagent_id);
        worker.name.clone_from(&task.name);
        worker.description.clone_from(&task.description);
        Some(worker)
    }

    fn turn_follows(&self, payload: &AgentHookPayload) -> bool {
        self.transcript_queues_notices
            && payload
                .transcript_path
                .as_deref()
                .is_some_and(claude_transcript::turn_follows_at)
    }

    fn resumes(&self, payload: &AgentHookPayload, context: &HookContext) -> bool {
        match self.resumption {
            Resumption::Never => false,
            Resumption::Always => true,
            Resumption::WhenGeminiSettingsSay => gemini_settings::wakes_for_background_shells(
                &context.environment,
                payload.working_directory.as_deref(),
            ),
        }
    }

    /// A listed shell is named by the agent's id for it; a subagent by its
    /// kind where the list says, and anything else by what the agent calls it.
    fn workers(&self, tasks: &[BackgroundTask]) -> Vec<WorkerReport> {
        tasks
            .iter()
            .filter(|task| self.waking_task_types.contains(&task.task_type.as_str()))
            .map(|task| {
                let mut worker = WorkerReport::new(&task.id, WorkerPhase::Working);
                if task.task_type == SHELL_TASK_TYPE {
                    worker.is_background_shell = Some(true);
                } else {
                    worker.kind = Some(
                        task.subagent_type
                            .clone()
                            .unwrap_or_else(|| task.task_type.clone()),
                    );
                }
                worker
            })
            .collect()
    }
}

/// From a prompt on: a start's conversation may never be written, and resuming
/// it fails; an ending can land after the next start. Not a subagent's either.
fn names_resumable_conversation(event: &AgentHookEvent, payload: &AgentHookPayload) -> bool {
    event.state != ReportedState::Idle && payload.subagent_id.is_none()
}

#[cfg(test)]
mod tests;
