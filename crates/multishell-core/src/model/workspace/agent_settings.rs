use super::SavedWorkspace;
use crate::integrations::agents::effective_id;
use crate::model::project::Project;

impl SavedWorkspace {
    /// The agent All Projects names, `None` for none.
    pub fn global_agent_id(&self) -> Option<&str> {
        effective_id(self.preferred_agent_id.as_deref(), None)
    }

    /// The agent a new agent tab starts in this project, `None` for none.
    pub fn effective_agent_id<'a>(&'a self, project: &'a Project) -> Option<&'a str> {
        effective_id(
            self.preferred_agent_id.as_deref(),
            project.settings.preferred_agent_id.as_deref(),
        )
    }

    /// The project's flags where they override and `id` is its agent, else
    /// the global line for `id`. Blank is the override to none; see settings/values-and-trust.md.
    pub fn effective_agent_flags<'a>(&'a self, project: &'a Project, id: &str) -> &'a str {
        let project_override = (self.effective_agent_id(project) == Some(id))
            .then_some(project.settings.agent_flags.as_deref())
            .flatten();
        project_override
            .or_else(|| self.agent_flags.get(id).map(String::as_str))
            .unwrap_or_default()
    }

    /// The global switch as it reads: off while All Projects names no agent,
    /// whatever was saved, so a project's own agent does not bring it back.
    pub fn auto_starts_agent_globally(&self) -> bool {
        self.auto_starts_agent && self.global_agent_id().is_some()
    }

    pub fn auto_starts_agent_on_create_globally(&self) -> bool {
        self.auto_starts_agent_on_create && self.global_agent_id().is_some()
    }

    pub fn sends_conflicts_to_preferred_agent_globally(&self) -> bool {
        self.sends_conflicts_to_preferred_agent && self.global_agent_id().is_some()
    }

    /// Whether a new tab in this project starts its agent: the project's say
    /// where it has one, else the global, and only with an agent in force.
    pub fn auto_starts_agent(&self, project: &Project) -> bool {
        project
            .settings
            .auto_starts_agent
            .unwrap_or_else(|| self.auto_starts_agent_globally())
            && self.effective_agent_id(project).is_some()
    }

    /// The same for the tab a worktree created here opens.
    pub fn auto_starts_agent_on_create(&self, project: &Project) -> bool {
        project
            .settings
            .auto_starts_agent_on_create
            .unwrap_or_else(|| self.auto_starts_agent_on_create_globally())
            && self.effective_agent_id(project).is_some()
    }

    /// Whether a merge or rebase here that stops on conflicts opens the agent
    /// on them unasked.
    pub fn sends_conflicts_to_preferred_agent(&self, project: &Project) -> bool {
        project
            .settings
            .sends_conflicts_to_preferred_agent
            .unwrap_or_else(|| self.sends_conflicts_to_preferred_agent_globally())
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

    fn workspace() -> SavedWorkspace {
        let mut workspace = SavedWorkspace {
            preferred_agent_id: Some("claude".to_owned()),
            ..SavedWorkspace::default()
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

    #[test]
    fn a_global_switch_is_off_with_no_global_agent_until_the_project_turns_it_on() {
        let switched_on = |agent: Option<&str>| SavedWorkspace {
            preferred_agent_id: agent.map(str::to_owned),
            auto_starts_agent: true,
            auto_starts_agent_on_create: true,
            sends_conflicts_to_preferred_agent: true,
            ..SavedWorkspace::default()
        };
        let in_force = |workspace: &SavedWorkspace, project: &Project| {
            [
                workspace.auto_starts_agent(project),
                workspace.auto_starts_agent_on_create(project),
                workspace.sends_conflicts_to_preferred_agent(project),
            ]
        };
        let with_its_own_agent = project(Some("codex"), None);
        let mut turned_on = with_its_own_agent.clone();
        turned_on.settings.auto_starts_agent = Some(true);
        turned_on.settings.auto_starts_agent_on_create = Some(true);
        turned_on.settings.sends_conflicts_to_preferred_agent = Some(true);

        for no_agent in [None, Some("none")] {
            let workspace = switched_on(no_agent);
            assert_eq!(in_force(&workspace, &with_its_own_agent), [false; 3]);
            assert_eq!(in_force(&workspace, &turned_on), [true; 3]);
        }
        let workspace = switched_on(Some("claude"));
        assert_eq!(in_force(&workspace, &with_its_own_agent), [true; 3]);
        assert_eq!(
            in_force(&workspace, &project(Some("none"), None)),
            [false; 3]
        );
    }

    #[test]
    fn a_projects_own_say_on_sending_conflicts_beats_the_global() {
        let mut workspace = workspace();
        let mut own = project(None, None);
        own.settings.sends_conflicts_to_preferred_agent = Some(true);
        assert!(workspace.sends_conflicts_to_preferred_agent(&own));
        assert!(!workspace.sends_conflicts_to_preferred_agent(&project(None, None)));

        workspace.sends_conflicts_to_preferred_agent = true;
        own.settings.sends_conflicts_to_preferred_agent = Some(false);
        assert!(!workspace.sends_conflicts_to_preferred_agent(&own));
        assert!(workspace.sends_conflicts_to_preferred_agent(&project(None, None)));
    }
}
