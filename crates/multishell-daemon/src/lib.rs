//! What runs on the machine a worktree lives on, served to the app over the protocol. See
//! docs/develop/daemon/overview.md.

mod agent_detection;
pub mod agent_hooks;
mod agent_requests;
mod app_bundle;
mod auto_rename;
mod blocking_work;
mod client;
mod connection;
pub mod control;
mod daemon;
mod debug_counts;
pub mod drops_directory;
mod editor_detection;
mod editor_launch;
mod file_reading;
mod file_requests;
mod file_url;
mod git_watch;
pub mod helper_socket;
mod host_daemon;
mod installed_git;
mod login_environment;
mod open_file_limit;
mod program_images;
mod protocol;
mod pty;
mod remote_host;
mod repository_facts;
mod request_answers;
mod running_copy;
mod running_operations;
mod sessions;
mod shell_detection;
mod shell_integration;
mod state_paths;
pub mod terminal_snapshot;
#[cfg(feature = "test-support")]
pub mod test_support;
mod text_search_request;
mod timed_wait;
mod tool_requests;
mod window_requests;
mod work_recording;
mod worktree_requests;
pub mod worktrees;

pub use agent_detection::HostAgents;
pub use app_bundle::app_bundle_around;
pub use auto_rename::{RenameFailure, RenameOutcome, RenameRun};
pub use client::{
    Attachment, Client, ClientError, Reply, SessionUpdate, WindowRequest, WorktreeStateEvent,
};
pub use connection::{InProcessDaemon, connect_in_process, start_in_process};
pub use daemon::{DaemonSetup, LaunchFileFailure};
pub use debug_counts::{DebugCounts, SessionUsage};
pub use editor_launch::{EditorRun, EditorRunFailure};
pub use file_reading::{
    CommittedImage, DiffLine, FileContent, FileOpening, FileRead, FileReadOrder, ImageBytes,
    LineKind, LinkOpening, TEXT_SIZE_LIMIT, names_a_kind_links_open, opens_as_image,
};
pub use git_watch::{
    FolderWatcher, GitStateEvent, GitWatchOrder, ScannedBranches, SharedSettingsReading,
    WatchedProject, WatchedWorktree, WatcherBatch,
};
pub use host_daemon::{
    HostDaemonError, IDLE_EXIT, SERVE_COMMAND, STDIO_FLAG, relay_standard_streams, serve_host,
};
pub use login_environment::{LoginEnvironment, ToolRun, run_tool};
pub use open_file_limit::raise_open_file_limit;
pub use program_images::accept_program_pngs;
pub use protocol::{
    ActionRun, ClipboardRequest, FrameError, HandshakeError, LaunchCommand, RequestFailure,
    SessionId, SessionLaunch, SessionProgram, SessionState, SessionSummary, StateDetail, StateNews,
    WindowAsk, WorkerSummary,
};
pub use remote_host::{BuildShelf, HostLink, HostStatus, RemoteHost, keep_connected, ssh_on_path};
pub use repository_facts::{
    CircleCiSlugFailure, GITHUB_HOST, GitHubCandidate, GitHubRepository, RemoteRepository,
    RepositoryFacts, RepositoryQuestion, WantsGitHub,
};
pub use running_copy::{BroughtForward, bring_running_copy_forward};
pub use sessions::{SESSION_OUTPUT_THREAD_NAME, SESSIONS_THREAD_NAME, held_memory};
pub use shell_detection::HostShells;
pub use state_paths::StatePaths;
pub use timed_wait::sleep_until;
pub use work_recording::{RecordedWork, WorkTally};
