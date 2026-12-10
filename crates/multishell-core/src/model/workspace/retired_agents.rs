use super::Workspace;
use crate::shared::agent_ids::{RETIRED_IDS, effective_id};

fn is_retired(id: Option<&str>) -> bool {
    id.is_some_and(|id| RETIRED_IDS.contains(&id))
}

impl Workspace {
    /// A stored id of a dropped agent raised an install alert every run, so
    /// it is forgotten on load: a tab restores as a plain shell, a preference
    /// falls back.
    pub(crate) fn forget_retired_agents(&mut self) {
        for project in &mut self.projects {
            let settings = &mut project.settings;
            let project_override = settings.preferred_agent_id.as_deref();
            // A project's flags were written for the agent it ran, and another rejects them.
            if is_retired(effective_id(
                self.preferred_agent_id.as_deref(),
                project_override,
            )) {
                settings.agent_flags = None;
            }
            if is_retired(project_override) {
                settings.preferred_agent_id = None;
            }
        }
        for session in &mut self.sessions {
            if is_retired(session.agent_id.as_deref()) {
                session.agent_id = None;
                session.title.clear();
            }
        }
        if is_retired(self.preferred_agent_id.as_deref()) {
            self.preferred_agent_id = None;
        }
        if is_retired(self.rename_agent_id.as_deref()) {
            self.rename_agent_id = None;
            self.rename_model = None;
            self.rename_effort = None;
        }
    }
}
