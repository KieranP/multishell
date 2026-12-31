//! What is asked of git. Git is run, not linked; docs/design/architecture.md
//! says why.
#![cfg_attr(
    test,
    allow(
        clippy::string_slice,
        reason = "a panic is how a test fails, and what it leaves behind goes with its folder"
    )
)]

mod binary_check;
mod blocking_work;
mod branch_name;
mod branch_scan;
mod branch_upstreams;
mod branches;
mod changes_past_head;
mod command_name;
pub mod committed_side;
mod common_directory;
mod diff_algorithm;
mod executable;
mod fetch;
mod file_change;
mod file_listing;
mod folder_kind;
mod git_run;
mod head;
mod ignored_paths;
mod index_files;
mod merge_base;
mod merges;
mod network_run;
mod output_text;
mod own_upstreams;
mod push;
mod ref_names;
mod reflog;
mod refusal;
mod remotes;
mod rename_material;
mod status;
mod stopped_operation;
mod submodule_work;
#[cfg(any(test, feature = "test-support"))]
pub mod test_repository;
mod text_search;
mod update_method;
mod worktree_list;
mod worktree_records;

pub use binary_check::is_binary;
pub use branch_name::is_valid_branch_name;
pub use branch_scan::{
    BranchScan, DefaultBranch, LocalBranch, USUAL_DEFAULT_BRANCH, USUAL_DEFAULT_BRANCHES,
    branch_refs, scan_branches, scan_refs,
};
pub use branch_upstreams::{
    BranchUpstream, PublishedBranch, PublishedBranches, published_branches,
};
pub use branches::{
    BranchDeletion, NewWorktreeBranches, branch_blocking, branch_tip, default_branch_name,
    delete_branch, has_local_branch, new_worktree_branches, start_point_ref,
};
pub use changes_past_head::{ChangesPastHead, has_changes_past_head};
pub use common_directory::common_git_directory;
pub use executable::{git_on_path, git_on_search_path};
pub use fetch::fetch;
pub use file_change::{ChangeKind, FileChange, FileLines};
pub use file_listing::{
    ChangesSince, FileListing, FileListingOrder, FolderContents, FolderEntry, ListedComparison,
    TRACKED_PATH_LIMIT, folder_contents, is_left_off_disk, list_files,
};
pub use folder_kind::{FolderKind, folder_kind};
pub use git_run::{
    REPOSITORY_LOCATING_VARIABLES, output_of, run, run_unless_stopped, run_with_variables,
    set_login_variables,
};
pub use head::{commits_on_no_branch, current_branch_ref, head_commit};
pub use ignored_paths::{ignored_paths, is_ignored};
pub use index_files::{IndexFiles, index_files};
pub use merges::{MergeEvidence, MergeState, MergeVerdict, merge_read_slots, read_merges};
pub use network_run::NetworkFailure;
use output_text::{count_in, lines, path_lines};
pub use own_upstreams::{ReflogAnswers, own_upstreams};
pub use push::{commits_past, configured_push_remote, push_branch, remote_has_branch};
pub use ref_names::{REMOTE_PREFIX, local_branch_ref, short_local_branch};
pub use refusal::GitRefusal;
pub use remotes::{
    GitRemote, RemoteSettings, USUAL_REMOTE, is_on_a_remote, remote_of, remote_settings, remotes,
};
pub use rename_material::{DIFF_BYTE_LIMIT, RenameMaterial, rename_material};
pub use status::{
    FileMarks, StatusCounting, UntrackedLineMemo, WorktreeStatus, changed_file_count, read_status,
    uncommitted_changes,
};
pub use stopped_operation::{
    UnfinishedUpdate, UpdateStart, conflicted_paths, held_index_lock, is_picking_commits,
    is_stop_from, unfinished_update, unfinished_update_method, update_start,
};
pub use submodule_work::submodules_hold_work;
pub use text_search::{
    TextSearchAnswer, TextSearchEnd, TextSearchFailure, TextSearchFileHits, TextSearchHit,
    TextSearchOutcome, TextSearchQuery, TextSearchResults, search_text,
};
pub use update_method::UpdateMethod;
pub use worktree_list::{
    ListedWorktree, is_listed, list_worktrees, listed_on, listed_where, same_place,
};
pub use worktree_records::{WorktreeRecords, record_directory_from_git_file, record_naming};
