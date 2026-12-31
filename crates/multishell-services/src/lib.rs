//! Each project's pull requests and CI runs, read through this machine's `gh`
//! and `circleci` and matched to its branches. See docs/design/services/reads.md.
#![cfg_attr(
    test,
    allow(
        clippy::string_slice,
        reason = "a panic is how a test fails, and what it leaves behind goes with its folder"
    )
)]

mod ask_each;
mod blocking_work;
mod branch_matching;
mod check_logs;
mod checkouts;
mod ci_failure_report;
mod ci_run;
mod ci_run_history;
mod ci_run_reads;
mod circleci;
mod failed_read;
mod github;
mod has_passed;
mod host_clients;
mod installed_tools;
mod listed_records;
mod merged_heads;
mod page_address;
mod project_read;
mod pull_request;
mod pull_request_address;
mod pull_request_checks;
mod pull_request_merge;
mod pull_request_page_read_once;
mod pull_request_reads;
mod pull_request_writes;
mod pushed_repositories;
mod readings;
mod repository_address;
mod review_threads;
mod service_order;
mod services_handle;
mod stand_in;
#[cfg(test)]
mod test_support;
mod tool_command_name;
mod tool_runner;
mod tool_statuses;
mod watch;
mod web_page;

pub use check_logs::CheckLog;
pub use checkouts::MachineFolder;
pub use ci_failure_report::{CiFailureExcerpt, CiFailureReport};
pub use ci_run::{CiJob, CiRun, CiRunDetails, CiRunStatus, CiWorkflow};
pub use ci_run_history::CiRunHistory;
pub use pull_request::{PullRequest, PullRequestBlocker, PullRequestReview, PullRequestState};
pub use pull_request_checks::{MergeBlocker, PullRequestCheck, PullRequestChecks, merge_blockers};
pub use pull_request_merge::{
    MergeMessage, MergeMethod, MergeOptions, PullRequestMerge, PullRequestWrite,
    PullRequestWriteEnd, WriteNumber,
};
pub use pull_request_page_read_once::PullRequestPageParts;
pub use readings::{
    BranchServices, CiPageReading, LastRead, ProjectServices, PullRequestPageReading,
    ServiceReadFailure, ServiceReadProblem, ServiceReadSource, ServiceStanding, ServiceState,
    ToolAbilities,
};
pub use review_threads::{ReviewThread, ReviewThreads, ThreadComment};
pub use service_order::{
    ServiceEvent, ServiceOrder, ServicePanel, ServiceProject, ServiceWorktree,
};
pub use services_handle::ServicesHandle;
pub use stand_in::{ServiceStandIn, ServiceStandInUnreadable};
pub use tool_statuses::ServiceToolStatus;
pub use web_page::ServiceWebPage;
