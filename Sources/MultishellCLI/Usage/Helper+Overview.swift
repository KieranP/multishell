import MultishellCore

extension Helper {
  static let overviewGroups = [
    HelpGroup(
      title: "App",
      entries: [
        HelpEntry(name: "open", summary: "Start the app, or bring it forward"),
        HelpEntry(name: "quit", summary: "Quit without the confirmation"),
        HelpEntry(name: "info", summary: "Pid, files, windows, anything up on screen"),
        HelpEntry(name: "config", summary: "Read or change global and project settings"),
        HelpEntry(name: "--version", summary: "The protocol versions this helper speaks"),
      ],
    ),
    HelpGroup(
      title: "Projects and worktrees",
      entries: [
        HelpEntry(name: "projects", summary: "Add, remove, order, fetch, refresh"),
        HelpEntry(name: "worktrees", summary: "Create, show, update from base, hide, remove"),
        HelpEntry(name: "actions", summary: "List and run a worktree's project actions"),
      ],
    ),
    HelpGroup(
      title: "Tabs and panes",
      entries: [
        HelpEntry(name: "tabs", summary: "Open, show, move, rename, resize, close"),
        HelpEntry(name: "panes", summary: "Split, type, paste, press keys, read, wait"),
      ],
    ),
    HelpGroup(
      title: "Review and services",
      entries: [
        HelpEntry(name: "review", summary: "List, add, send and clear review comments"),
        HelpEntry(name: "pr", summary: "Send a pull request's checks and threads to an agent"),
        HelpEntry(name: "ci", summary: "Send a CI run's failures to an agent"),
        HelpEntry(name: "files", summary: "The Files panel's list"),
      ],
    ),
    HelpGroup(
      title: "Interface",
      entries: [
        HelpEntry(name: "board", summary: "The Agents Dashboard as drawn"),
        HelpEntry(name: "sidebar", summary: "The sidebar's rows as drawn"),
        HelpEntry(name: "ui", summary: "Views, settings, dialogs, menus, the switcher"),
        HelpEntry(name: "window", summary: "Window and panel sizes"),
        HelpEntry(name: "debug", summary: "Samples, logs, screenshots, service stand-ins"),
      ],
    ),
    HelpGroup(
      title: "Hooks and shell integration",
      entries: [
        HelpEntry(name: stateName, summary: "Report a pane's state, as a hook does"),
        HelpEntry(
          name: AgentHookCatalogue.subcommand,
          summary: "Report the state an agent's hook payload stands for",
        ),
        HelpEntry(name: commandStartedName, summary: "Report a shell command starting"),
        HelpEntry(name: commandFinishedName, summary: "Report it finishing"),
        HelpEntry(name: relayName, summary: "Report bash's commands from one process"),
        HelpEntry(name: installHooksName, summary: "Write the hooks into an agent's file"),
        HelpEntry(name: removeHooksName, summary: "Take them back out"),
      ],
    ),
  ]

  private static let overviewUsage = [
    HelpEntry(name: "multishell <command> <subcommand> [arguments]", summary: ""),
    HelpEntry(name: "multishell help <command>", summary: "A command's arguments"),
    HelpEntry(
      name: "multishell help \(environmentTopic)",
      summary: "What a pane's shell is given",
    ),
  ]

  private static let overviewExamples = [
    #"multishell worktrees add feat/login --agent claude --prompt "Add login""#,
    "multishell tabs open WORKTREE_ID -- npm run dev",
    "multishell panes split --down --agent codex",
    "multishell panes read PANE_ID --lines 40 --plain",
    "multishell review send",
  ]

  private static let overviewNotes = """
    Ids come from the list commands: p-3f9a2c1d and w-8b1e04aa for projects
    and worktrees, UUIDs for tabs and panes. Output is JSON; panes read and
    debug log print text with --plain. Given no worktree or tab, review, pr,
    ci, ui show pull-request|ci and panes split use the pane this runs in. A
    debug build's helper drives the debug app, a release build's the release
    app.
    """

  static func overview(style: TextStyle) -> String {
    let usage = HelpGroup(title: "Usage", entries: overviewUsage).rendered(style: style)
    let sections =
      [
        style.bold("multishell") + ": drive the Multishell app from a shell or an agent",
        usage,
      ]
      + overviewGroups.map { $0.rendered(style: style) }
      + [
        ([style.bold("Examples")] + overviewExamples.map { "  " + $0 }).joined(separator: "\n"),
        overviewNotes,
      ]
    return sections.joined(separator: "\n\n") + "\n"
  }
}
