//! The reads of the shown worktree's files and changes, and of the submodules
//! and nested clones opened in them. See docs/design/files/panel.md.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{App, Context};
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::ClientError;
use multishell_git::{FileListing, FileListingOrder, FolderKind};

use super::FilesPanel;
use super::file_tree::have_same_paths;
use super::followed_folders::FollowedFolders;
use super::listing_order::listing_key;
use super::panel_page::PanelPage;
use super::worktree_panel::{LandedListing, ListingKey, listed_repositories, opened_repositories};
use crate::app::log_error;
use crate::files::path_inside;
use crate::hosts::Hosts;
use crate::workspace_state::saved_workspace;

impl FilesPanel {
    /// What the shown list would be read for now; `None` on a page that lists no files.
    pub(super) fn shown_listing_key(&self, cx: &App) -> Option<ListingKey> {
        let page = Self::shown_page(cx).filter(|page| page.lists_files())?;
        listing_key(self.worktree.as_ref()?, page, cx)
    }

    /// Reads the shown list where what it was read for has moved. One of the same order under
    /// way lands first, and the next waits out its pace; another order's is dropped.
    pub(super) fn read_if_stale(&mut self, cx: &mut Context<FilesPanel>) {
        let Some(key) = self.shown_listing_key(cx) else {
            return;
        };
        let Some((_, state)) = self.shown_state_mut() else {
            return;
        };
        let last = state.listed_key.as_ref();
        let is_same_order = last.is_some_and(|last| last.order == key.order);
        if state.has_read(&key) || (is_same_order && state.reading.is_some()) {
            return;
        }
        let wait = state.list_pace.rest();
        if !is_same_order || wait.is_zero() {
            return self.read_listing(key, cx);
        }
        state.reading = Some(cx.spawn(async move |panel, cx| {
            cx.background_executor().timer(wait).await;
            let _gone = panel.update(cx, |panel, cx| panel.read_after_the_pause(cx));
        }));
    }

    fn read_after_the_pause(&mut self, cx: &mut Context<FilesPanel>) {
        let key = self.shown_listing_key(cx);
        let Some((_, state)) = self.shown_state_mut() else {
            return;
        };
        state.reading = None;
        if let Some(key) = key.filter(|key| !state.has_read(key)) {
            self.read_listing(key, cx);
        }
    }

    fn read_listing(&mut self, key: ListingKey, cx: &mut Context<FilesPanel>) {
        let client = self
            .worktree
            .as_ref()
            .and_then(|worktree| Hosts::of_worktree(worktree, cx));
        let (Some(client), Some((worktree, state))) = (client, self.shown_state_mut()) else {
            return;
        };
        let reading = client.list_files(worktree.to_path_buf(), key.order.clone());
        let started = Instant::now();
        state.listed_key = Some(key.clone());
        state.reading = Some(cx.spawn(async move |panel, cx| {
            let read = reading.await;
            let _gone = panel.update(cx, |panel, cx| {
                panel.land_listing(&worktree, key, started.elapsed(), read, cx);
            });
        }));
        cx.notify();
    }

    pub(super) fn land_listing(
        &mut self,
        worktree: &WorktreeId,
        key: ListingKey,
        cost: Duration,
        read: Result<FileListing, ClientError>,
        cx: &mut Context<FilesPanel>,
    ) {
        let has_moved = self.shown_listing_key(cx).is_some_and(|now| now != key);
        let since = key.order.since;
        let order = repositories_order(worktree, cx);
        let Some(state) = self.worktrees.get_mut(worktree) else {
            return;
        };
        state.list_pace.note_answered(cost, &read);
        state.reading = None;
        match read {
            Ok(listing) => {
                state.failed_since = None;
                let landed = LandedListing::new(listing, since);
                let listing = &landed.files;
                let opened = landed.ignored_roots.opened_folders(&state.expanded);
                let mut repositories = opened_repositories(&state.expanded, listing, None);
                state
                    .ignored_folders
                    .contents
                    .retain(|folder, _| opened.contains(folder));
                state
                    .linked_folders
                    .retain(|folder, _| opened.contains(folder));
                state.ignored_folders.reads.forget();
                let FollowedFolders { contents, reads } = &mut state.repositories;
                let listed = listed_repositories(listing, None, contents);
                contents.retain(|folder, _| listed.contains(folder));
                reads.keep_only(|folder| listed.contains(folder));
                let has_new_order = state.repositories_order != order;
                state.repositories_order = order;
                repositories.retain(|folder| {
                    has_new_order
                        || !contents.contains_key(folder)
                        || contents
                            .keys()
                            .chain(reads.out_of_date())
                            .filter(|open| *open == folder || path_inside(folder, open).is_some())
                            .any(|open| {
                                reads.is_out_of_date(open)
                                    || is_told_of_elsewhere(&worktree.join(open), worktree, cx)
                            })
                });
                state.show_listing(landed);
                for folder in opened {
                    self.read_folder(worktree.clone(), folder, cx);
                }
                for folder in repositories {
                    self.read_repository(worktree.clone(), folder, cx);
                }
            }
            Err(error) => {
                log_error("listing a worktree's files", &error);
                state.failed_since = Some(since);
            }
        }
        if has_moved {
            self.read_if_stale(cx);
        }
        cx.notify();
    }

    /// A submodule or nested clone as it opens: its own files and changes, or
    /// none where nobody initialised it.
    pub(super) fn read_repository(
        &mut self,
        worktree: WorktreeId,
        folder: String,
        cx: &mut Context<FilesPanel>,
    ) {
        let (Some(client), Some(order), Some(state)) = (
            Hosts::of_worktree(&worktree, cx),
            repositories_order(&worktree, cx),
            self.worktrees.get_mut(&worktree),
        ) else {
            return;
        };
        let top = worktree.join(&folder);
        let started = Instant::now();
        let read_folder = folder.clone();
        let task = cx.spawn(async move |panel, cx| {
            let read = match client.folder_kind(top.clone()).await {
                Ok(FolderKind::Repository { is_top: true, .. }) => {
                    client.list_files(top, order).await.map(Some)
                }
                // Inside a worktree git finds one repository or another unless it failed.
                Ok(FolderKind::NotARepository) => Ok(None),
                Ok(_) => Ok(Some(FileListing::default())),
                Err(error) => Err(error),
            };
            let _gone = panel.update(cx, |panel, cx| {
                panel.land_repository(&worktree, read_folder, started.elapsed(), read, cx);
            });
        });
        state.repositories.reads.begin(folder, task);
    }

    /// `None` read is git failing in a folder that is there, which keeps the last files.
    pub(super) fn land_repository(
        &mut self,
        worktree: &WorktreeId,
        folder: String,
        cost: Duration,
        read: Result<Option<FileListing>, ClientError>,
        cx: &mut Context<FilesPanel>,
    ) {
        let Some(state) = self.worktrees.get_mut(worktree) else {
            return;
        };
        let repositories = &mut state.repositories;
        repositories.reads.note_answered(&folder, cost, &read);
        match read {
            Ok(None) => {}
            Ok(Some(listing)) => {
                let listing = Arc::new(listing);
                let nested = opened_repositories(&state.expanded, &listing, Some(&folder));
                let listed = listed_repositories(&listing, Some(&folder), &repositories.contents);
                let is_kept =
                    |path: &String| path_inside(&folder, path).is_none() || listed.contains(path);
                repositories.contents.retain(|path, _| is_kept(path));
                repositories.reads.under_way.retain(|path, _| is_kept(path));
                let last = repositories.contents.insert(folder, listing.clone());
                match last {
                    Some(last) if last == listing => {}
                    Some(last) if have_same_paths(&last, &listing) => state.built_rows = None,
                    _ => state.opened_folder_moved(),
                }
                for folder in nested {
                    self.read_repository(worktree.clone(), folder, cx);
                }
                cx.notify();
            }
            Err(error) => log_error("listing a submodule's files", &error),
        }
        self.read_owed_folders(cx);
    }
}

/// What the Files page lists an opened repository with.
fn repositories_order(worktree: &WorktreeId, cx: &App) -> Option<FileListingOrder> {
    let key = listing_key(worktree, PanelPage::Files, cx)?;
    Some(FileListingOrder {
        lists_ignored: false,
        ..key.order
    })
}

/// Whether `folder` is in another worktree the app lists, as a change belongs to the deepest.
fn is_told_of_elsewhere(folder: &Path, shown: &WorktreeId, cx: &App) -> bool {
    let mut listed = saved_workspace(cx).into_iter().flat_map(|it| &it.worktrees);
    listed.any(|it| {
        it.id() != shown && it.id().starts_with(shown.as_path()) && folder.starts_with(it.id())
    })
}
