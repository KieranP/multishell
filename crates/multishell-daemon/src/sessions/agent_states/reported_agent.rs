use std::path::PathBuf;

/// The agent that last reported in a pane and the process it named: what is
/// at a prompt is not what the tab was opened as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::sessions) struct ReportedAgent {
    pub(in crate::sessions) agent_id: String,
    /// The reporting program, where the report named one. A report without a
    /// pid is trusted for as long as the session lives.
    pub(in crate::sessions) pid: Option<i32>,
    /// Where it said it runs, which its file mentions are read from.
    pub(in crate::sessions) directory: Option<PathBuf>,
}

impl ReportedAgent {
    /// With no pid or directory, the one an earlier report of the same agent
    /// gave stands, or the poll could never see it go.
    pub(in crate::sessions) fn reported(
        agent_id: &str,
        pid: Option<i32>,
        directory: Option<&str>,
        after: Option<&ReportedAgent>,
    ) -> ReportedAgent {
        let same = after.filter(|known| known.agent_id == agent_id);
        ReportedAgent {
            agent_id: agent_id.to_owned(),
            pid: pid.or(same.and_then(|known| known.pid)),
            directory: directory
                .map(PathBuf::from)
                .or_else(|| same.and_then(|known| known.directory.clone())),
        }
    }
}
