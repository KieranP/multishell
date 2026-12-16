//! The images a page draws from elsewhere: a worktree's through its host's daemon, and a
//! remote one over HTTPS from a public address alone.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use gpui::{App, Global};
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::{Client, ImageBytes};
use multishell_rendered_page::{ImageAddress, ImageReply, RemoteImages};
use tokio::runtime::Handle;
use tokio::sync::watch;

use super::super::file_tab::client_of;
use crate::app::log_error;
use crate::hosts::Hosts;

/// What a page's remote images may take up, kept for the page's next re-read.
const KEPT_BYTES: usize = 8 << 20;

/// One for every page, as its limits are on all it fetches.
#[derive(Default)]
struct EveryPagesRemoteImages(Arc<RemoteImages>);

impl Global for EveryPagesRemoteImages {}

/// Asks for one tab's images, and keeps its remote ones: each save of the file opens its page
/// again, which would otherwise fetch every badge and shift as they came.
#[derive(Clone)]
pub(super) struct PageImages {
    /// `None` where no daemon runs, so nothing is drawn.
    runtime: Option<Handle>,
    client: Option<Client>,
    worktree: WorktreeId,
    remote: Arc<RemoteImages>,
    kept: Arc<Mutex<KeptImages>>,
}

#[derive(Default)]
struct KeptImages {
    by_address: HashMap<String, Vec<u8>>,
    byte_count: usize,
}

impl KeptImages {
    fn keep(&mut self, address: String, bytes: &[u8]) {
        let is_kept = self.by_address.contains_key(&address);
        if !is_kept && self.byte_count + bytes.len() <= KEPT_BYTES {
            self.byte_count += bytes.len();
            self.by_address.insert(address, bytes.to_vec());
        }
    }
}

impl PageImages {
    pub(super) fn of(worktree: &WorktreeId, cx: &mut App) -> PageImages {
        PageImages {
            runtime: Hosts::runtime(cx),
            client: client_of(worktree, cx),
            worktree: worktree.clone(),
            remote: cx.default_global::<EveryPagesRemoteImages>().0.clone(),
            kept: Arc::default(),
        }
    }

    /// What answers one page's asks, until the sender of `page_open` drops with the page.
    pub(super) fn loader(
        &self,
        page_open: watch::Receiver<()>,
    ) -> impl Fn(ImageAddress, ImageReply) + Send + Sync + use<> {
        let images = self.clone();
        move |address, reply| images.answer(address, reply, page_open.clone())
    }

    fn answer(&self, address: ImageAddress, reply: ImageReply, mut page_open: watch::Receiver<()>) {
        let Some(runtime) = &self.runtime else {
            return reply.answer(None);
        };
        let images = self.clone();
        runtime.spawn(async move {
            tokio::select! {
                _closed = page_open.changed() => {}
                bytes = images.bytes(address) => reply.answer(bytes),
            }
        });
    }

    async fn bytes(&self, address: ImageAddress) -> Option<Vec<u8>> {
        match address {
            ImageAddress::Worktree(path) => self.worktree_image(path).await,
            ImageAddress::Remote(address) => self.remote_image(address).await,
        }
    }

    async fn worktree_image(&self, path: String) -> Option<Vec<u8>> {
        let client = self.client.as_ref()?;
        let read = client.read_page_image(self.worktree.clone(), path).await;
        read.inspect_err(|error| log_error("reading a page's image", error))
            .ok()?
            .map(|ImageBytes(bytes)| bytes)
    }

    async fn remote_image(&self, address: String) -> Option<Vec<u8>> {
        let kept = || self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(bytes) = kept().by_address.get(&address) {
            return Some(bytes.clone());
        }
        let fetched = self.remote.fetch(&address).await;
        let image = fetched
            .inspect_err(|error| log_error("fetching a page's image", error))
            .ok()?;
        kept().keep(address, &image.bytes);
        Some(image.bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_images_are_kept_up_to_the_cap_and_each_counted_once() {
        let mut kept = KeptImages::default();
        kept.keep("a".to_owned(), &vec![1; KEPT_BYTES - 10]);
        kept.keep("a".to_owned(), &[1; 10]);
        kept.keep("too-large".to_owned(), &[2; 11]);
        kept.keep("b".to_owned(), &[3; 10]);

        assert_eq!(kept.byte_count, KEPT_BYTES);
        let mut addresses: Vec<&String> = kept.by_address.keys().collect();
        addresses.sort_unstable();
        assert_eq!(addresses, ["a", "b"]);
    }
}
