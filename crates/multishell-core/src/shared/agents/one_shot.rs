use super::TaskArgument;

/// A flag and the value after it, which some agents take only behind a
/// prefix: Codex sets effort through `-c model_reasoning_effort=<level>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FlagWithValue {
    pub(super) name: &'static str,
    pub(super) value_prefix: &'static str,
}

impl FlagWithValue {
    pub(super) const fn plain(name: &'static str) -> Self {
        Self {
            name,
            value_prefix: "",
        }
    }

    fn arguments(self, value: &str) -> [String; 2] {
        [
            self.name.to_owned(),
            format!("{}{value}", self.value_prefix),
        ]
    }
}

const MODEL_FLAG: FlagWithValue = FlagWithValue::plain("--model");

/// A model a one-shot run may be asked for, by the name its CLI takes, and
/// the efforts its CLI accepts for it: none for an agent with no effort flag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentModel {
    pub id: &'static str,
    pub efforts: Vec<&'static str>,
}

/// How an agent answers one prompt and exits, no tool of its own able to
/// touch the worktree. Auto Rename's run; see Docs/design/agents/auto-rename.md.
#[derive(Debug, PartialEq, Eq)]
pub struct OneShot {
    /// The subcommand, the print mode and the tools taken away, in that order.
    pub(super) leading_arguments: &'static [&'static str],
    pub(super) prompt_argument: TaskArgument,
    /// `None` for an agent with no effort flag, which runs at its own default.
    pub(super) effort_flag: Option<FlagWithValue>,
    /// Laid over the login shell's, for what an agent takes no flag for.
    pub environment: &'static [(&'static str, &'static str)],
    /// What Rename model offers; Docs/design/agents/auto-rename.md says why
    /// they are a list.
    pub models: Vec<AgentModel>,
}

impl OneShot {
    pub fn takes_effort(&self) -> bool {
        self.effort_flag.is_some()
    }

    /// The listed model's, else what every listed model takes: the default
    /// model, or one the catalogue dropped, runs as the user's config says.
    pub fn efforts(&self, model: Option<&str>) -> Vec<&'static str> {
        if let Some(listed) = self.models.iter().find(|it| Some(it.id) == model) {
            return listed.efforts.clone();
        }
        let Some(first) = self.models.first() else {
            return Vec::new();
        };
        first
            .efforts
            .iter()
            .copied()
            .filter(|effort| self.models.iter().all(|it| it.efforts.contains(effort)))
            .collect()
    }

    pub fn offers_model(&self, model: &str) -> bool {
        self.models.iter().any(|it| it.id == model)
    }

    /// What every setter and the run check an effort by, so none reaches a
    /// CLI that its model does not take.
    pub fn offers_effort(&self, effort: &str, model: Option<&str>) -> bool {
        self.efforts(model).contains(&effort)
    }

    /// Run directly, not through a shell, so the prompt keeps its line breaks.
    pub fn arguments(
        &self,
        prompt: &str,
        model: Option<&str>,
        effort: Option<&str>,
    ) -> Vec<String> {
        let mut arguments: Vec<String> = self
            .leading_arguments
            .iter()
            .map(|it| (*it).to_owned())
            .collect();
        if let Some(model) = model {
            arguments.extend(MODEL_FLAG.arguments(model));
        }
        if let (Some(flag), Some(effort)) = (self.effort_flag, effort) {
            arguments.extend(flag.arguments(effort));
        }
        arguments.extend(self.prompt_argument.arguments_for_prompt(prompt));
        arguments
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::super::{AGENTS, agent};
    use super::*;

    const PROMPT: &str = "Name this branch.";

    fn one_shot(id: &str) -> &'static OneShot {
        &agent(id).unwrap().one_shot
    }

    fn arguments(id: &str, model: Option<&str>, effort: Option<&str>) -> Vec<String> {
        one_shot(id).arguments(PROMPT, model, effort)
    }

    fn tail(arguments: &[String], count: usize) -> &[String] {
        &arguments[arguments.len() - count..]
    }

    #[test]
    fn each_agent_runs_one_prompt_with_no_tool_that_could_touch_the_worktree() {
        assert_eq!(
            arguments("claude", None, None),
            [
                "-p",
                "--no-session-persistence",
                "--strict-mcp-config",
                "--setting-sources",
                "user",
                "--tools",
                "",
                "--",
                PROMPT
            ]
        );
        assert_eq!(
            arguments("codex", None, None),
            [
                "exec",
                "--sandbox",
                "read-only",
                "--ephemeral",
                "--color",
                "never",
                "-c",
                "mcp_servers={}",
                "--",
                PROMPT
            ]
        );
        assert_eq!(
            arguments("gemini", None, None),
            ["--approval-mode", "plan", &format!("--prompt={PROMPT}")]
        );
        assert_eq!(
            arguments("antigravity", None, None),
            ["--mode", "plan", &format!("--print={PROMPT}")]
        );
        assert_eq!(
            arguments("copilot", None, None),
            [
                "--silent",
                "--no-ask-user",
                "--disable-builtin-mcps",
                "--deny-tool=shell",
                "--deny-tool=write",
                &format!("--prompt={PROMPT}")
            ]
        );
        assert_eq!(
            arguments("opencode", None, None),
            ["run", "--standalone", "--", PROMPT]
        );
    }

    #[test]
    fn opencode_takes_no_permission_flag_so_its_config_denies_every_one() {
        assert_eq!(
            one_shot("opencode").environment,
            [
                ("OPENCODE_CONFIG_CONTENT", r#"{"permission":"deny"}"#),
                ("OPENCODE_DISABLE_PROJECT_CONFIG", "1")
            ]
        );
        for id in ["claude", "codex", "gemini", "antigravity", "copilot"] {
            assert!(one_shot(id).environment.is_empty(), "{id}");
        }
    }

    #[test]
    fn a_model_and_an_effort_go_before_the_prompt_in_each_agents_spelling() {
        assert_eq!(
            tail(&arguments("claude", Some("sonnet"), Some("low")), 6),
            ["--model", "sonnet", "--effort", "low", "--", PROMPT]
        );
        assert_eq!(
            tail(&arguments("codex", Some("gpt-6-luna"), Some("high")), 6),
            [
                "--model",
                "gpt-6-luna",
                "-c",
                "model_reasoning_effort=high",
                "--",
                PROMPT
            ]
        );
        assert_eq!(
            tail(&arguments("copilot", Some("gpt-5.5"), Some("minimal")), 5),
            [
                "--model",
                "gpt-5.5",
                "--reasoning-effort",
                "minimal",
                &format!("--prompt={PROMPT}")
            ]
        );
        assert_eq!(
            tail(
                &arguments("antigravity", Some("gemini-4-argon"), Some("high")),
                5
            ),
            [
                "--model",
                "gemini-4-argon",
                "--effort",
                "high",
                &format!("--print={PROMPT}")
            ]
        );
        assert_eq!(
            tail(
                &arguments("opencode", Some("anthropic/claude-haiku-5-5"), None),
                4
            ),
            ["--model", "anthropic/claude-haiku-5-5", "--", PROMPT]
        );
    }

    #[test]
    fn an_agent_with_no_effort_flag_is_passed_no_effort_whatever_it_is_asked() {
        for id in ["gemini", "opencode"] {
            let one_shot = one_shot(id);
            assert!(!one_shot.takes_effort());
            assert!(one_shot.models.iter().all(|it| it.efforts.is_empty()));
            assert_eq!(
                one_shot.arguments(PROMPT, None, Some("high")),
                one_shot.arguments(PROMPT, None, None)
            );
        }
    }

    #[test]
    fn every_model_of_an_agent_with_an_effort_flag_offers_efforts() {
        for id in ["claude", "codex", "copilot", "antigravity"] {
            let one_shot = one_shot(id);
            assert!(one_shot.takes_effort());
            assert!(
                one_shot.models.iter().all(|it| !it.efforts.is_empty()),
                "{id}"
            );
        }
    }

    #[test]
    fn the_agents_default_model_offers_only_the_efforts_every_model_takes() {
        let codex = one_shot("codex");
        assert!(codex.efforts(Some("gpt-6-sol")).contains(&"ultra"));
        assert_eq!(codex.efforts(None), ["low", "medium", "high", "xhigh"]);
        assert!(codex.offers_effort("ultra", Some("gpt-6-sol")));
        assert!(!codex.offers_effort("ultra", None));
    }

    #[test]
    fn a_model_the_catalogue_does_not_list_offers_the_default_models_efforts_as_it_runs_as_that() {
        let codex = one_shot("codex");
        assert_eq!(codex.efforts(Some("gpt-4-retired")), codex.efforts(None));
        assert!(!codex.offers_model("gpt-4-retired"));
        assert!(codex.offers_model("gpt-5.5"));
    }

    #[test]
    fn each_agent_lists_a_model_once() {
        for agent in AGENTS.iter() {
            let ids: Vec<&str> = agent.one_shot.models.iter().map(|it| it.id).collect();
            assert!(!ids.is_empty(), "{}", agent.id);
            assert_eq!(
                ids.iter().collect::<HashSet<_>>().len(),
                ids.len(),
                "{}",
                agent.id
            );
        }
    }

    #[test]
    fn the_prompt_keeps_its_line_breaks_since_no_shell_reads_it() {
        let prompt = "Name this.\n\nCommits:\n- Fix it";
        let claude = one_shot("claude").arguments(prompt, None, None);
        assert_eq!(claude.last().unwrap(), prompt);
        let gemini = one_shot("gemini").arguments(prompt, None, None);
        assert_eq!(gemini.last().unwrap(), &format!("--prompt={prompt}"));
    }

    #[test]
    fn a_prompt_opening_with_a_dash_is_never_read_as_a_flag() {
        let codex = one_shot("codex").arguments("-h", None, None);
        assert_eq!(tail(&codex, 2), ["--", "-h "]);
        let copilot = one_shot("copilot").arguments("-h", None, None);
        assert_eq!(copilot.last().unwrap(), "--prompt=-h");
    }
}
