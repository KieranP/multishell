//! Where a rendered page's images come from: the daemon of its worktree's host, and the web.

use std::sync::Arc;

use gpui::{App, Global};
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::Client;
use multishell_rendered_page::{PageImage, RemoteImages, TypedImage};
use tokio::runtime::Handle;
#[cfg(target_os = "macos")]
use tokio::task::JoinSet;

use super::file_tab::client_of;
use crate::hosts::Hosts;

/// One for the run, as its limits are on all it fetches.
#[derive(Default)]
struct PageRemoteImages(Arc<RemoteImages>);

impl Global for PageRemoteImages {}

#[derive(Clone)]
pub(super) struct ImageSources {
    worktree: WorktreeId,
    client: Option<Client>,
    remote: Arc<RemoteImages>,
    pub(super) runtime: Option<Handle>,
}

impl ImageSources {
    pub(super) fn of(worktree: &WorktreeId, cx: &mut App) -> ImageSources {
        ImageSources {
            worktree: worktree.clone(),
            client: client_of(worktree, cx),
            remote: cx.default_global::<PageRemoteImages>().0.clone(),
            runtime: Hosts::runtime(cx),
        }
    }

    /// `None` for an image that is not there, is refused or did not come. Run it on `runtime`.
    pub(super) async fn read(self, image: PageImage) -> Option<TypedImage> {
        match image {
            PageImage::Worktree(path) => {
                let bytes = self.client?.read_page_image(self.worktree, path).await;
                Some(TypedImage::of_worktree_file(bytes.ok()??.0))
            }
            PageImage::Remote(address) => {
                let image = self.remote.fetch(&address).await.ok()?;
                Some(TypedImage::of_remote(image))
            }
        }
    }

    /// Awaited anywhere. The read stops as this is dropped.
    #[cfg(target_os = "macos")]
    pub(super) async fn read_on_runtime(self, image: PageImage) -> Option<TypedImage> {
        let runtime = self.runtime.clone()?;
        let mut reading = JoinSet::new();
        reading.spawn_on(self.read(image), &runtime);
        reading.join_next().await?.ok()?
    }
}
