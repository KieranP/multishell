//! A text search's answer: each batch of files as git finds them, then the
//! reply. See docs/design/files/project-search.md.

use multishell_git::{
    GitRefusal, TextSearchEnd, TextSearchFailure, TextSearchOutcome, search_text,
};
use tokio::sync::mpsc;

use crate::protocol::requests::SearchText;
use crate::protocol::{Event, Frame, RequestFailure, RequestId};
use crate::request_answers::git;
use crate::running_operations::RunningOperations;

type SearchEnd = Result<TextSearchEnd, TextSearchFailure>;

/// Registered as it is called, so a stop right behind the request finds it.
pub(crate) fn searching(
    id: RequestId,
    search: SearchText,
    operations: &RunningOperations,
    outgoing: &mpsc::Sender<Frame>,
) -> impl Future<Output = Result<SearchEnd, RequestFailure>> + Send + use<> {
    let (running, mut stopped) = operations.start(search.operation);
    let outgoing = outgoing.clone();
    async move {
        let _running = running;
        let SearchText {
            worktree, query, ..
        } = search;
        let (found, mut batches) = mpsc::unbounded_channel();
        let search = async {
            let git = git().await?;
            search_text(&git, &worktree, &query, &mut stopped, move |files| {
                let _client_gone = found.send(files);
            })
            .await
            .map_err(|error| RequestFailure::Git(GitRefusal::Unanswered(error.to_string())))
        };
        let send_batches = async {
            while let Some(files) = batches.recv().await {
                let batch = Event::TextFound { request: id, files };
                if outgoing.send(Frame::Event(batch)).await.is_err() {
                    break;
                }
            }
        };
        match tokio::join!(search, send_batches).0? {
            TextSearchOutcome::Ended(end) => Ok(Ok(end)),
            TextSearchOutcome::Failed(failure) => Ok(Err(failure)),
            TextSearchOutcome::Stopped => Err(RequestFailure::Stopped),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use multishell_git::TextSearchQuery;
    use multishell_git::test_repository::repository;
    use uuid::Uuid;

    use super::*;

    fn search_for(text: &str, worktree: PathBuf) -> SearchText {
        SearchText {
            operation: Uuid::new_v4(),
            worktree,
            query: TextSearchQuery {
                text: text.to_owned(),
                ..TextSearchQuery::default()
            },
        }
    }

    #[tokio::test]
    async fn a_search_stopped_by_its_operation_answers_stopped() {
        let (_scratch, top) = repository();
        let operations = RunningOperations::default();
        let asked = search_for("x", top);
        let operation = asked.operation;
        let (outgoing, _sent) = mpsc::channel(4);
        let search = searching(RequestId(1), asked, &operations, &outgoing);

        operations.stop(operation);

        assert_eq!(search.await, Err(RequestFailure::Stopped));
    }

    #[tokio::test]
    async fn the_files_found_are_sent_under_the_request_and_the_reply_says_how_it_ended() {
        let (_scratch, top) = repository();
        std::fs::write(top.join("a.txt"), "marker\n").unwrap();
        let (outgoing, mut sent) = mpsc::channel(4);
        let operations = RunningOperations::default();

        let asked = search_for("marker", top);

        let end = searching(RequestId(7), asked, &operations, &outgoing).await;

        let Some(Frame::Event(Event::TextFound { request, files })) = sent.recv().await else {
            panic!("no files sent");
        };
        assert_eq!((request, files[0].path.as_str()), (RequestId(7), "a.txt"));
        let whole = TextSearchEnd { is_capped: false };
        assert_eq!(end, Ok(Ok(whole)));
    }
}
