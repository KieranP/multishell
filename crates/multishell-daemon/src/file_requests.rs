//! The answers to the Files panel's and file tabs' requests: its lists, an
//! ignored folder's entries, a search, an opening, a clicked link's and a file's
//! read, each run off the connection's read loop.

use crate::file_reading::{
    LinkOpening, file_opening, is_file_gone, link_opening, page_image, read_file,
};
use crate::git::{SearchOutcome, folder_entries, list_files, search_text};
use crate::protocol::{ReplyBody, RequestBody, RequestFailure};
use crate::worktree_requests::{Answering, RunningOperations, git, refused};

/// `None` for any other request.
pub(crate) fn answer_later(
    body: &RequestBody,
    operations: &RunningOperations,
) -> Option<Answering> {
    let answering: Answering = match body {
        RequestBody::ListFiles { worktree, order } => {
            let (worktree, order) = (worktree.clone(), order.clone());
            Box::pin(async move {
                list_files(&git().await?, &worktree, &order)
                    .await
                    .map(|listing| ReplyBody::Files(Box::new(listing)))
                    .map_err(refused)
            })
        }
        RequestBody::ReadFolder { worktree, folder } => {
            let (worktree, folder) = (worktree.clone(), folder.clone());
            Box::pin(async move {
                tokio::task::spawn_blocking(move || folder_entries(&worktree, &folder))
                    .await
                    .map(ReplyBody::FolderEntries)
                    .map_err(|error| RequestFailure::Git(error.to_string()))
            })
        }
        RequestBody::SearchText {
            operation,
            worktree,
            query,
        } => {
            let (operation, worktree, query) = (*operation, worktree.clone(), query.clone());
            let operations = operations.clone();
            // Registered before the read loop reads on, so a stop right behind it finds it.
            let mut stopped = operations.start(operation);
            Box::pin(async move {
                let searched = match git().await {
                    Ok(git) => search_text(&git, &worktree, &query, &mut stopped).await,
                    Err(failure) => {
                        operations.finish(operation);
                        return Err(failure);
                    }
                };
                operations.finish(operation);
                match searched {
                    Ok(SearchOutcome::Found(results)) => Ok(ReplyBody::TextFound(Ok(results))),
                    Ok(SearchOutcome::Failed(failure)) => Ok(ReplyBody::TextFound(Err(failure))),
                    Ok(SearchOutcome::Stopped) => Err(RequestFailure::Stopped),
                    Err(error) => Err(RequestFailure::Git(error.to_string())),
                }
            })
        }
        RequestBody::OpenFile { worktree, path } => {
            let (worktree, path) = (worktree.clone(), path.clone());
            Box::pin(async move {
                let opening = file_opening(&git().await?, &worktree, &path).await;
                Ok(ReplyBody::FileOpening(opening))
            })
        }
        RequestBody::OpenLink { directory, link } => {
            let (directory, link) = (directory.clone(), link.clone());
            Box::pin(async move {
                let judged = tokio::task::spawn_blocking(move || {
                    link_opening(&link, &directory, dirs::home_dir().as_deref())
                });
                let opening = judged.await.unwrap_or(LinkOpening::Refused);
                Ok(ReplyBody::LinkOpening(opening))
            })
        }
        RequestBody::ReadFile {
            worktree,
            path,
            order,
        } => {
            let (worktree, path, order) = (worktree.clone(), path.clone(), order.clone());
            Box::pin(async move {
                let read = read_file(&git().await?, &worktree, &path, &order).await;
                Ok(ReplyBody::FileRead(Box::new(read)))
            })
        }
        RequestBody::IsFileGone { worktree, path } => {
            let (worktree, path) = (worktree.clone(), path.clone());
            Box::pin(async move {
                tokio::task::spawn_blocking(move || is_file_gone(&path, &worktree))
                    .await
                    .map(ReplyBody::IsFileGone)
                    .map_err(|error| RequestFailure::Git(error.to_string()))
            })
        }
        RequestBody::ReadPageImage { worktree, path } => {
            let (worktree, path) = (worktree.clone(), path.clone());
            Box::pin(async move {
                tokio::task::spawn_blocking(move || page_image(&path, &worktree))
                    .await
                    .map(ReplyBody::PageImage)
                    .map_err(|error| RequestFailure::Git(error.to_string()))
            })
        }
        _ => return None,
    };
    Some(answering)
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::git::TextSearchQuery;
    use crate::git::test_repository::repository;

    #[tokio::test]
    async fn a_search_stopped_by_its_operation_answers_stopped() {
        let (_scratch, top) = repository();
        let operations = RunningOperations::default();
        let operation = Uuid::new_v4();
        let body = RequestBody::SearchText {
            operation,
            worktree: top,
            query: TextSearchQuery {
                text: "x".to_owned(),
                ..TextSearchQuery::default()
            },
        };
        let answering = answer_later(&body, &operations).unwrap();

        operations.stop(operation);

        assert_eq!(answering.await, Err(RequestFailure::Stopped));
    }

    #[tokio::test]
    async fn a_file_is_gone_once_deleted_or_a_folder_in_its_place_and_not_for_being_large() {
        let (_scratch, top) = repository();
        let is_gone = |path: &str| {
            let body = RequestBody::IsFileGone {
                worktree: top.clone(),
                path: path.to_owned(),
            };
            answer_later(&body, &RunningOperations::default()).unwrap()
        };
        std::fs::write(top.join("a.txt"), "text").unwrap();
        std::fs::write(top.join("empty.txt"), "").unwrap();
        std::fs::create_dir(top.join("folder")).unwrap();

        for (path, expected) in [
            ("a.txt", false),
            ("empty.txt", false),
            ("folder", true),
            ("none.txt", true),
            ("folder/none.txt", true),
        ] {
            let answer = is_gone(path).await;
            assert_eq!(answer, Ok(ReplyBody::IsFileGone(expected)), "{path}");
        }
    }

    #[tokio::test]
    async fn an_ignored_folder_is_read_one_level_off_the_read_loop() {
        let (_scratch, top) = repository();
        std::fs::create_dir_all(top.join("node_modules/pkg")).unwrap();
        let body = RequestBody::ReadFolder {
            worktree: top,
            folder: "node_modules".to_owned(),
        };

        let answer = answer_later(&body, &RunningOperations::default())
            .unwrap()
            .await;

        assert_eq!(
            answer,
            Ok(ReplyBody::FolderEntries(vec![crate::git::FolderEntry {
                name: "pkg".to_owned(),
                is_folder: true
            }]))
        );
    }
}
