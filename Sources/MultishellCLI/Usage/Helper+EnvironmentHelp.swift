import MultishellCore

extension Helper {
  static let environmentTopic = "environment"

  private static let environmentGroups = [
    HelpGroup(
      title: "Every shell in a pane",
      entries: [
        HelpEntry(name: SessionEnvironment.paneIDVariable, summary: "The pane's PANE_ID"),
        HelpEntry(name: SessionEnvironment.tabIDVariable, summary: "Its tab's TAB_ID"),
        HelpEntry(
          name: SessionEnvironment.worktreeIDVariable,
          summary: "Its worktree's WORKTREE_ID",
        ),
        HelpEntry(
          name: SessionEnvironment.worktreePathVariable,
          summary: "That worktree's directory",
        ),
        HelpEntry(
          name: WorktreePlaceholder.port.variable,
          summary: "First port of the worktree's block, if any",
        ),
        HelpEntry(name: SessionEnvironment.socketVariable, summary: "The socket reports go to"),
        HelpEntry(name: SessionEnvironment.appPIDVariable, summary: "The app's pid"),
        HelpEntry(
          name: SessionEnvironment.leadingPathVariable,
          summary: "PATH entries the shell puts back in front",
        ),
        HelpEntry(
          name: ShellLaunch.userZdotdirVariable,
          summary: "zsh only: your ZDOTDIR, which ours chains to",
        ),
      ],
    ),
    HelpGroup(
      title: "Also in a project action's script",
      entries: [
        HelpEntry(
          name: WorktreePlaceholder.branch.variable,
          summary: "The branch, or a short SHA",
        ),
        HelpEntry(
          name: WorktreePlaceholder.worktreeName.variable,
          summary: "The worktree's name in the sidebar",
        ),
        HelpEntry(
          name: WorktreePlaceholder.projectName.variable,
          summary: "The repository's name",
        ),
        HelpEntry(name: WorktreePlaceholder.projectPath.variable, summary: "The repository root"),
      ],
    ),
  ]

  private static let environmentNotes = """
    A custom agent command gets only the variables its placeholders read:
    {{branch}} reads MULTISHELL_BRANCH, {{worktree}} MULTISHELL_WORKTREE_NAME,
    and so on, with {{task}} in MULTISHELL_TASK. An agent's flags get no
    variables: each placeholder's value goes into the argument it was typed in.

    The worktree's id, path and port are what they were when the shell
    started: a tab moved to another worktree keeps the old ones until its
    shells are reopened. The pane and tab ids never change. An action unsets
    its extra variables before its tab's shell takes over.
    """

  static func environmentHelp(style: TextStyle) -> String {
    let heading =
      style.bold("multishell help \(environmentTopic)") + ": what a pane's shell is given"
    let sections =
      [heading] + environmentGroups.map { $0.rendered(style: style) } + [
        environmentNotes
      ]
    return sections.joined(separator: "\n\n") + "\n"
  }
}
