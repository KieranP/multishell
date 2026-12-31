//! The answers to the Files panel's and file tabs' requests, each run off the connection's read
//! loop.

use multishell_git::{folder_contents, list_files};

use super::{Answering, answering, git};
use crate::blocking_work::on_blocking_thread;
use crate::file_reading::{
    LinkOpening, file_opening, is_file_gone, link_opening, page_image, read_file,
};
use crate::git_watch::GitWatchHandle;
use crate::protocol::requests::FileRequest;

pub(crate) fn answer(request: FileRequest, watch: Option<&GitWatchHandle>) -> Answering {
    match request {
        FileRequest::ListFiles(asked) => {
            let memo = watch.map(GitWatchHandle::untracked_lines);
            answering(asked, |asked| async move {
                let (worktree, memo) = (&asked.worktree, memo.unwrap_or_default());
                let listing = list_files(&git().await?, worktree, &asked.order, &memo).await?;
                Ok(Box::new(listing))
            })
        }
        FileRequest::ReadFolder(asked) => answering(asked, |asked| async move {
            Ok(on_blocking_thread(move || folder_contents(&asked.worktree, &asked.folder)).await?)
        }),
        FileRequest::OpenFile(asked) => answering(asked, |asked| async move {
            Ok(file_opening(&git().await?, &asked.worktree, &asked.path, asked.drawn).await)
        }),
        FileRequest::OpenLink(asked) => answering(asked, |asked| async move {
            let judged = on_blocking_thread(move || {
                link_opening(&asked.link, &asked.directory, dirs::home_dir().as_deref())
            });
            Ok(judged.await.unwrap_or(LinkOpening::Refused))
        }),
        FileRequest::ReadFile(asked) => answering(asked, |asked| async move {
            let (worktree, path) = (&asked.worktree, &asked.path);
            let (order, held) = (&asked.order, asked.held_object.as_deref());
            let read = read_file(&git().await?, worktree, path, order, asked.drawn, held).await;
            Ok(Box::new(read))
        }),
        FileRequest::IsFileGone(asked) => answering(asked, |asked| async move {
            Ok(on_blocking_thread(move || is_file_gone(&asked.path, &asked.worktree)).await?)
        }),
        FileRequest::ReadPageImage(asked) => answering(asked, |asked| async move {
            Ok(on_blocking_thread(move || page_image(&asked.path, &asked.worktree)).await?)
        }),
    }
}

#[cfg(test)]
mod tests {
    use multishell_git::test_repository::repository;

    use super::*;
    use crate::protocol::ReplyBody;
    use crate::protocol::requests::{IsFileGone, ReadFolder};

    #[tokio::test]
    async fn a_file_is_gone_once_deleted_or_a_folder_in_its_place_and_not_for_being_large() {
        let (_scratch, top) = repository();
        let is_gone = |path: &str| {
            answer(
                FileRequest::IsFileGone(IsFileGone {
                    worktree: top.clone(),
                    path: path.to_owned(),
                }),
                None,
            )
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
        let request = FileRequest::ReadFolder(ReadFolder {
            worktree: top,
            folder: "node_modules".to_owned(),
        });

        let answer = answer(request, None).await;

        assert_eq!(
            answer,
            Ok(ReplyBody::FolderContents(multishell_git::FolderContents {
                entries: vec![multishell_git::FolderEntry {
                    name: "pkg".to_owned(),
                    is_folder: true
                }],
                linked_path: None,
            }))
        );
    }
}
