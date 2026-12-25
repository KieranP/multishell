//! The answers to the app's agent requests, run off the connection's read
//! loop: the login shell and the agent take as long as they take.

use crate::agent_detection::host_agents;
use crate::agent_hooks::{
    AgentHookChange, AgentHookFile, AgentHookRefusal, change_hooks, helper_reference, hook_files,
};
use crate::auto_rename::{RUN_BOUND, auto_rename};
use crate::blocking_work::on_blocking_thread;
use crate::login_environment::LoginEnvironment;
use crate::protocol::RequestFailure;
use crate::protocol::requests::AgentRequest;
use crate::request_answers::{Answering, answering, git};
use crate::running_operations::RunningOperations;

/// An operation is started as its answer is, so a stop right behind the request finds it.
pub(crate) fn answer(request: AgentRequest, operations: &RunningOperations) -> Answering {
    match request {
        AgentRequest::FindAgents(asked) => answering(asked, |_| async {
            let login = LoginEnvironment::of_this_host().await;
            Ok(on_blocking_thread(move || host_agents(&login)).await?)
        }),
        AgentRequest::AutoRename(asked) => answering(asked, |asked| {
            let (running, stopped) = operations.start(asked.operation);
            async move {
                let _running = running;
                let git = git().await?;
                let environment = LoginEnvironment::of_this_host().await;
                auto_rename(&git, &asked.run, &environment, RUN_BOUND, stopped)
                    .await
                    .ok_or(RequestFailure::Stopped)
            }
        }),
        AgentRequest::ReadAgentHooks(asked) => answering(asked, |_| agent_hooks_after(None)),
        AgentRequest::ChangeAgentHooks(asked) => answering(asked, |asked| {
            agent_hooks_after(Some((asked.agent, asked.change)))
        }),
    }
}

/// Every agent's file once `change` is made, in the login shell's
/// environment, where the agents look for their files.
async fn agent_hooks_after(
    change: Option<(String, AgentHookChange)>,
) -> Result<Vec<AgentHookFile>, RequestFailure> {
    let variables = LoginEnvironment::of_this_host().await.variables.clone();
    let reading = on_blocking_thread(move || -> Result<Vec<AgentHookFile>, _> {
        let helper = helper_reference(&variables).ok_or(AgentHookRefusal::NoHelperLink)?;
        if let Some((agent, change)) = change {
            change_hooks(&agent, change, &variables, &helper)?;
        }
        Ok(hook_files(&variables, &helper))
    });
    reading.await?.map_err(RequestFailure::AgentHooks)
}
