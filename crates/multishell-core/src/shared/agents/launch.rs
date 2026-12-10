//! The words an agent tab starts with: the agent and how it comes back, its
//! flags, then the task. See Docs/design/agents/launch-arguments.md.

use super::{Agent, CONVERSATION_PLACEHOLDER};
use crate::integrations::shells::split_words;
use crate::shared::worktree_placeholder::PlaceholderValues;

/// How a tab's agent comes back, if it is coming back at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Resumption<'a> {
    /// A saved tab starting again, rather than one opened now.
    pub is_restored: bool,
    /// The conversation the pane's agent last reported.
    pub conversation: Option<&'a str>,
    /// Another tab of the worktree runs the same agent, whose "latest"
    /// would be that tab's conversation.
    pub is_beside_another_tab_of_its_agent: bool,
}

/// The program and how it resumes; `None` where a restored tab has nothing
/// to resume, so it comes back a plain shell keeping its title.
fn launch_arguments(agent: &Agent, resumption: Resumption<'_>) -> Option<Vec<String>> {
    let program = agent.executable.to_owned();
    if !resumption.is_restored {
        return Some(vec![program]);
    }
    if let (Some(conversation), Some(by_id)) =
        (resumption.conversation, agent.conversation_resume_arguments)
    {
        let arguments = by_id
            .iter()
            .map(|it| it.replace(CONVERSATION_PLACEHOLDER, conversation));
        return Some(std::iter::once(program).chain(arguments).collect());
    }
    let latest = agent.resume_arguments?;
    if resumption.is_beside_another_tab_of_its_agent {
        return Some(vec![program]);
    }
    Some(
        std::iter::once(program)
            .chain(latest.iter().map(|it| (*it).to_owned()))
            .collect(),
    )
}

/// The flag line as arguments, its placeholders filled in one pass and an
/// unknown one left as typed, so the mistake shows in the tab.
fn flag_arguments(line: &str, values: &PlaceholderValues) -> Vec<String> {
    split_words(line)
        .iter()
        .map(|word| values.expand(word))
        .collect()
}

/// The whole command: the agent, its flags, then the task, which goes with
/// a tab's first launch only.
pub fn agent_command(
    agent: &Agent,
    resumption: Resumption<'_>,
    flag_line: &str,
    values: &PlaceholderValues,
    task: Option<&str>,
) -> Option<Vec<String>> {
    let mut words = launch_arguments(agent, resumption)?;
    words.extend(flag_arguments(flag_line, values));
    if let Some(task) = task.filter(|it| !it.is_empty()) {
        words.extend(agent.task_argument.arguments_for_task(task));
    }
    Some(words)
}

#[cfg(test)]
mod tests {
    use super::super::{AgentMark, OneShot, TaskArgument, agent};
    use super::*;
    use crate::shared::worktree_placeholder::sample;

    fn restored(conversation: Option<&str>) -> Resumption<'_> {
        Resumption {
            is_restored: true,
            conversation,
            is_beside_another_tab_of_its_agent: false,
        }
    }

    fn resumed(id: &str, conversation: Option<&str>) -> Option<Vec<String>> {
        launch_arguments(agent(id).unwrap(), restored(conversation))
    }

    #[test]
    fn a_new_tab_starts_afresh_and_a_restored_one_takes_the_catalogues_resume() {
        let claude = agent("claude").unwrap();
        assert_eq!(
            launch_arguments(claude, Resumption::default()),
            Some(vec!["claude".to_owned()])
        );
        assert_eq!(
            resumed("claude", None),
            Some(vec!["claude".to_owned(), "--continue".to_owned()])
        );
        assert_eq!(
            resumed("gemini", None),
            Some(vec![
                "gemini".to_owned(),
                "--resume".to_owned(),
                "latest".to_owned()
            ])
        );
    }

    #[test]
    fn an_agent_with_no_resume_comes_back_as_nothing_to_run() {
        let flagless = Agent {
            id: "flagless",
            name: "Flagless",
            executable: "flagless",
            task_argument: TaskArgument::Operand,
            mark: AgentMark::Monogram("Fl".to_owned()),
            one_shot: OneShot {
                leading_arguments: &[],
                prompt_argument: TaskArgument::Operand,
                effort_flag: None,
                environment: &[],
                models: Vec::new(),
            },
            resume_arguments: None,
            conversation_resume_arguments: None,
            file_mention_prefix: None,
            program_status_app: None,
        };
        assert_eq!(launch_arguments(&flagless, restored(None)), None);
    }

    #[test]
    fn a_reported_conversation_is_resumed_by_id_where_the_agent_takes_one() {
        let words = |list: &[&str]| list.iter().map(|it| (*it).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            resumed("claude", Some("c1")),
            Some(words(&["claude", "--resume", "c1"]))
        );
        assert_eq!(
            resumed("codex", Some("c1")),
            Some(words(&["codex", "resume", "c1"]))
        );
        assert_eq!(
            resumed("gemini", Some("c1")),
            Some(words(&["gemini", "--resume", "c1"]))
        );
        assert_eq!(
            resumed("copilot", Some("c1")),
            Some(words(&["copilot", "--resume=c1"]))
        );
        assert_eq!(
            resumed("opencode", Some("c1")),
            Some(words(&["opencode", "--continue"]))
        );
        let fresh = Resumption {
            conversation: Some("c1"),
            ..Resumption::default()
        };
        assert_eq!(
            launch_arguments(agent("claude").unwrap(), fresh),
            Some(words(&["claude"]))
        );
    }

    #[test]
    fn a_tab_beside_another_of_its_agent_does_not_take_that_ones_latest_conversation() {
        let beside = Resumption {
            is_beside_another_tab_of_its_agent: true,
            ..restored(None)
        };
        assert_eq!(
            launch_arguments(agent("claude").unwrap(), beside),
            Some(vec!["claude".to_owned()])
        );
        let by_id = Resumption {
            conversation: Some("c1"),
            ..beside
        };
        assert_eq!(
            launch_arguments(agent("claude").unwrap(), by_id).map(|it| it.len()),
            Some(3)
        );
    }

    #[test]
    fn a_flag_line_becomes_arguments_with_its_placeholders_filled_in() {
        let values = sample::values();
        assert_eq!(
            flag_arguments("--name={{branch}} --model opus", &values),
            ["--name=kieran/fix", "--model", "opus"]
        );
        assert!(flag_arguments("   ", &values).is_empty());
    }

    #[test]
    fn a_value_with_a_space_stays_one_argument() {
        let values = sample::values();
        assert_eq!(
            flag_arguments("--name={{worktree}}", &values),
            ["--name=The fix"]
        );
        assert_eq!(
            flag_arguments("--prompt 'be brief' --cwd {{worktree_path}}", &values),
            [
                "--prompt",
                "be brief",
                "--cwd",
                "/Users/dev/Work/multishell-worktrees/fix"
            ]
        );
    }

    #[test]
    fn an_unknown_placeholder_is_left_as_typed() {
        assert_eq!(
            flag_arguments("--name={{nonsense}}", &sample::values()),
            ["--name={{nonsense}}"]
        );
    }

    #[test]
    fn a_value_holding_a_placeholder_is_not_expanded_again() {
        let values = PlaceholderValues {
            branch: "feat/{{project}}".to_owned(),
            worktree_name: "{{project_path}}".to_owned(),
            ..sample::values()
        };
        assert_eq!(
            flag_arguments("--name={{branch}}", &values),
            ["--name=feat/{{project}}"]
        );
        assert_eq!(
            flag_arguments("--w={{worktree}}", &values),
            ["--w={{project_path}}"]
        );
    }

    #[test]
    fn a_branch_name_is_one_argument_expanded_but_never_run() {
        for hostile in [
            "$(touch /tmp/pwned)",
            "`touch /tmp/pwned`",
            "a;touch /tmp/pwned",
        ] {
            let values = sample::values_on_branch(hostile);
            assert_eq!(
                flag_arguments("--name={{branch}}", &values),
                [format!("--name={hostile}")]
            );
        }
    }

    #[test]
    fn the_task_follows_the_flags_and_a_resumed_tab_keeps_its_flags() {
        let claude = agent("claude").unwrap();
        let values = sample::values();
        assert_eq!(
            agent_command(
                claude,
                Resumption::default(),
                "--model opus",
                &values,
                Some("Fix the redirect")
            ),
            Some(
                ["claude", "--model", "opus", "--", "Fix the redirect"]
                    .map(str::to_owned)
                    .to_vec()
            )
        );
        assert_eq!(
            agent_command(claude, restored(None), "--name={{branch}}", &values, None),
            Some(
                ["claude", "--continue", "--name=kieran/fix"]
                    .map(str::to_owned)
                    .to_vec()
            )
        );
        assert_eq!(
            agent_command(claude, Resumption::default(), "", &values, Some("")),
            Some(vec!["claude".to_owned()])
        );
    }
}
