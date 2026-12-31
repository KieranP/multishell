use std::path::Path;

use crate::ci_run::{CiRun, CiRunStatus};

/// What the fake tools in `folder` were asked, a line a call.
pub(crate) fn tool_calls(folder: &Path) -> String {
    std::fs::read_to_string(folder.join("calls")).unwrap_or_default()
}

/// One of `feat` that has passed.
pub(crate) fn ci_run() -> CiRun {
    CiRun {
        id: "r".to_owned(),
        branch: "feat".to_owned(),
        commit: "abc1234".to_owned(),
        subject: None,
        status: CiRunStatus::Passed,
        is_finished: true,
        created_at: None,
        repository: None,
    }
}
