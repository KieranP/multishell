//! What runs on the machine a worktree lives on, served to the app over the protocol. See
//! Docs/develop/rust-daemon/overview.md.

mod agent_detection;
pub mod agent_hooks;
mod agent_requests;
mod auto_rename;
mod bounded_run;
mod client;
mod connection;
pub mod control;
mod daemon;
mod debug_counts;
pub mod drops_directory;
mod editor_detection;
mod editor_launch;
mod executable;
mod file_reading;
mod file_requests;
mod file_url;
mod git;
mod git_watch;
pub mod helper_socket;
mod host_daemon;
mod inherited_shell_state;
mod login_environment;
mod open_file_limit;
mod printable_text;
mod process;
mod process_log;
mod program_command_name;
mod program_images;
mod protocol;
mod pty;
mod remote_host;
pub mod resource_usage;
mod running_copy;
mod service_tools;
mod services;
mod sessions;
mod shell_detection;
mod shell_integration;
mod state_paths;
pub mod terminal_snapshot;
mod tool_requests;
mod window_requests;
mod work_recording;
mod worktree_requests;
pub mod worktrees;

pub use agent_detection::HostAgents;
pub use auto_rename::{RenameFailure, RenameOutcome, RenameRun};
pub use client::{
    Attachment, Client, ClientError, SessionUpdate, WindowRequest, WorktreeStateEvent,
};
pub use connection::{InProcessDaemon, connect_in_process, start_in_process};
pub use daemon::DaemonSetup;
pub use debug_counts::{DebugCounts, SessionUsage};
pub use editor_launch::{EditorRun, EditorRunFailure};
pub use file_reading::{
    CommittedImage, DiffLine, FileContent, FileOpening, FileRead, FileReadOrder, IMAGE_SIZE_LIMIT,
    ImageBytes, LineKind, LinkOpening, TEXT_SIZE_LIMIT, names_a_kind_links_open, opens_as_image,
    opens_in_default_application,
};
pub use git::{
    BranchDeletion, BranchUpstream, ChangeKind, ChangesSince, DefaultBranch, FileChange, FileLines,
    FileListing, FileListingOrder, FileMarks, FolderEntry, FolderKind, ListedComparison,
    ListedWorktree, MATCH_LIMIT, MergeEvidence, MergeState, MergeVerdict, NewWorktreeBranches,
    StatusCounting, TRACKED_PATH_LIMIT, TextSearchFailure, TextSearchFileHits, TextSearchHit,
    TextSearchQuery, TextSearchResults, WorktreeStatus, is_valid_branch_name,
};
pub use git_watch::{
    FolderWatcher, GitStateEvent, GitWatchOrder, SharedSettingsReading, WatchedPanel,
    WatchedProject, WatchedWorktree, WatcherBatch,
};
pub use host_daemon::{HostDaemonError, IDLE_EXIT, relay_standard_streams, serve_host};
pub use open_file_limit::raise_open_file_limit;
pub use printable_text::printable;
pub use process_log::{LoggedLine, lines_logged_since, log_error};
pub use program_images::accept_program_pngs;
pub use protocol::{
    ActionRun, ClipboardRequest, ColorReports, DEFAULT_IMAGE_STORAGE_LIMIT,
    DEFAULT_SCROLLBACK_BYTES, FrameError, HandshakeError, LaunchCommand, RequestFailure,
    SessionColors, SessionExit, SessionId, SessionLaunch, SessionState, SessionSummary,
    StateDetail, StateNews, TerminalRules, TerminalSize, WindowAsk, WorkerSummary,
};
pub use remote_host::{
    BuildShelf, HostLink, HostStatus, HostSystem, HostsStandIn, RemoteFailure, RemoteHost,
    keep_connected, ssh_on_path,
};
pub use running_copy::{BroughtForward, bring_running_copy_forward};
pub use service_tools::ServiceToolStatus;
pub use services::{
    BranchServices, CheckLog, CiFailureExcerpt, CiFailureReport, CiJob, CiPageReading, CiRun,
    CiRunDetails, CiRunHistory, CiRunStatus, CiWorkflow, MergeBlocker, MergeMessage, MergeMethod,
    MergeOptions, ProjectServices, PullRequest, PullRequestBlocker, PullRequestCheck,
    PullRequestChecks, PullRequestMerge, PullRequestPageParts, PullRequestPageReading,
    PullRequestReview, PullRequestState, PullRequestWrite, PullRequestWriteEnd, RemoteRepository,
    ReviewThread, ReviewThreads, ServiceReadFailure, ServiceReadProblem, ServiceReadSource,
    ServiceReading, ServiceStandIn, ServiceStandInUnreadable, ServiceStanding, ServiceWebPage,
    ThreadComment, WriteNumber, merge_blockers,
};
pub use sessions::{SESSION_OUTPUT_THREAD_NAME, SESSIONS_THREAD_NAME, held_memory};
pub use shell_detection::HostShells;
pub use state_paths::StatePaths;
pub use work_recording::{ProgramRun, RecordedWork, WorkTally};
