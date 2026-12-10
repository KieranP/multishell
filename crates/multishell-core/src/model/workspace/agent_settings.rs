use super::Workspace;
use crate::model::project::Project;
use crate::shared::agent_ids::effective_id;

impl Workspace {
    /// The agent a new agent tab starts in this project, `None` for none.
    pub fn effective_agent_id<'a>(&'a self, project: &'a Project) -> Option<&'a str> {
        effective_id(
            self.preferred_agent_id.as_deref(),
            project.settings.preferred_agent_id.as_deref(),
        )
    }

    /// The project's flags where they override and `id` is its agent, else
    /// the global line for `id`. Blank is the override to none; see settings.md.
    pub fn effective_agent_flags<'a>(&'a self, project: &'a Project, id: &str) -> &'a str {
        let project_override = (self.effective_agent_id(project) == Some(id))
            .then_some(project.settings.agent_flags.as_deref())
            .flatten();
        project_override
            .or_else(|| self.agent_flags.get(id).map(String::as_str))
            .unwrap_or_default()
    }

    /// Whether a new tab in this project starts its agent: the project's say
    /// where it has one, else the global, and only with an agent in force.
    pub fn auto_starts_agent(&self, project: &Project) -> bool {
        project
            .settings
            .auto_starts_agent
            .unwrap_or(self.auto_starts_agent)
            && self.effective_agent_id(project).is_some()
    }

    /// The same for the tab a worktree created here opens.
    pub fn auto_starts_agent_on_create(&self, project: &Project) -> bool {
        project
            .settings
            .auto_starts_agent_on_create
            .unwrap_or(self.auto_starts_agent_on_create)
            && self.effective_agent_id(project).is_some()
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn project(agent: Option<&str>, flags: Option<&str>) -> Project {
        let mut project = Project::new(Path::new("/code/widgets"));
        project.settings.preferred_agent_id = agent.map(str::to_owned);
        project.settings.agent_flags = flags.map(str::to_owned);
        project
    }

    fn workspace() -> Workspace {
        let mut workspace = Workspace {
            preferred_agent_id: Some("claude".to_owned()),
            ..Workspace::default()
        };
        workspace
            .agent_flags
            .insert("claude".to_owned(), "--model opus".to_owned());
        workspace
            .agent_flags
            .insert("codex".to_owned(), "--search".to_owned());
        workspace
    }

    #[test]
    fn the_projects_agent_overrides_the_global_and_none_turns_it_off() {
        let workspace = workspace();
        assert_eq!(
            workspace.effective_agent_id(&project(None, None)),
            Some("claude")
        );
        assert_eq!(
            workspace.effective_agent_id(&project(Some("codex"), None)),
            Some("codex")
        );
        assert_eq!(
            workspace.effective_agent_id(&project(Some("none"), None)),
            None
        );
    }

    #[test]
    fn the_projects_flags_replace_the_global_line_only_for_its_own_agent() {
        let workspace = workspace();
        let overriding = project(None, Some("--model haiku"));
        assert_eq!(
            workspace.effective_agent_flags(&overriding, "claude"),
            "--model haiku"
        );
        assert_eq!(
            workspace.effective_agent_flags(&overriding, "codex"),
            "--search"
        );
        assert_eq!(
            workspace.effective_agent_flags(&project(None, Some("")), "claude"),
            ""
        );
        assert_eq!(
            workspace.effective_agent_flags(&project(None, None), "gemini"),
            ""
        );
    }

    #[test]
    fn an_agent_starts_on_its_own_only_where_one_is_in_force() {
        let mut workspace = workspace();
        workspace.auto_starts_agent = true;
        let mut opted_out = project(None, None);
        opted_out.settings.auto_starts_agent = Some(false);
        assert!(workspace.auto_starts_agent(&project(None, None)));
        assert!(!workspace.auto_starts_agent(&opted_out));
        assert!(!workspace.auto_starts_agent(&project(Some("none"), None)));
        let mut on_create = project(None, None);
        on_create.settings.auto_starts_agent_on_create = Some(true);
        assert!(workspace.auto_starts_agent_on_create(&on_create));
        assert!(!workspace.auto_starts_agent_on_create(&project(None, None)));
    }
}
