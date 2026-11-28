import MultishellCore

extension AppModel {
  /// A command the command line names, else the agent it names or the
  /// worktree's own where it gives a task, else a shell.
  func paneLaunch(
    command: [String]?,
    agentID: String?,
    task: String?,
    in worktree: Worktree,
  ) -> Result<PaneLaunch, ControlRefusal> {
    if let command, let program = command.first {
      return .success(
        PaneLaunch(
          title: program.executableName,
          command: commandThroughLoginShell(command, in: worktree),
        )
      )
    }
    let fallback = effectiveAgentID(for: worktree)
    return agentToStart(agentID, task: task, otherwise: fallback).map { chosen in
      guard let chosen else { return PaneLaunch() }
      return PaneLaunch(
        title: agentDisplayName(chosen),
        agentID: chosen,
        task: task?.isEmpty == false ? task : nil,
      )
    }
  }

  /// The worktree's shell takes over when the command quits.
  private func commandThroughLoginShell(_ command: [String], in worktree: Worktree) -> [String] {
    let (shell, handOver) = TabCommand.loginShell(handingOverTo: shellPath(for: worktree))
    return TabCommand.running(command, shell: shell, handOver: handOver)
  }
}
