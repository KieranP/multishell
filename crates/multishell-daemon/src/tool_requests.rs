//! The answers that need the host's login shell, run off the connection's read
//! loop since the shell takes its time.

use crate::blocking_work::on_blocking_thread;
use crate::daemon::Daemon;
use crate::editor_detection::editors_on_path;
use crate::editor_launch::run_editor;
use crate::git_watch::GitWatchHandle;
use crate::login_environment::LoginEnvironment;
use crate::protocol::requests::ToolRequest;
use crate::repository_facts::RepositoryFacts;
use crate::request_answers::{Answering, answering, git};
use crate::shell_detection::{host_shells, listed_shells};

/// `watch` is the asking connection's.
pub(crate) fn answer(
    request: ToolRequest,
    daemon: &Daemon,
    watch: Option<&GitWatchHandle>,
) -> Answering {
    match request {
        ToolRequest::FindEditors(asked) => answering(asked, |_| async {
            let login = LoginEnvironment::of_this_host().await;
            Ok(on_blocking_thread(move || editors_on_path(&login)).await?)
        }),
        ToolRequest::RunEditor(run) => answering(run, |run| async move {
            let login = LoginEnvironment::of_this_host().await;
            Ok(run_editor(&run, &login).await)
        }),
        ToolRequest::FindShells(asked) => answering(asked, |_| async {
            let login = LoginEnvironment::of_this_host().await;
            Ok(on_blocking_thread(move || host_shells(&login, &listed_shells())).await?)
        }),
        ToolRequest::AskLoginShellAgain(asked) => answering(asked, |_| {
            let daemon = daemon.clone();
            let note_answer = watch.map(GitWatchHandle::login_shell_noter);
            async move {
                daemon.ask_login_shell_again().await;
                if let Some(note_answer) = note_answer {
                    note_answer();
                }
                Ok(())
            }
        }),
        ToolRequest::ReadRepository(question) => answering(question, |question| {
            let daemon = daemon.clone();
            async move {
                let git = git().await?;
                let facts =
                    RepositoryFacts::answering(&question, &git, daemon.tool_environment()).await;
                Ok(facts.map(Box::new))
            }
        }),
    }
}
