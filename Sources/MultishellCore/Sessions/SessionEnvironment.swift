import Foundation

/// What every shell the app starts finds in its environment, so a hook or a
/// script inside it can name its pane when it reports a state.
public enum SessionEnvironment {
  public static let paneIDVariable = "MULTISHELL_PANE_ID"
  public static let tabIDVariable = "MULTISHELL_TAB_ID"
  public static let worktreeIDVariable = "MULTISHELL_WORKTREE_ID"
  /// The name an action's script and a hook read the same path under.
  public static let worktreePathVariable = WorktreePlaceholder.worktreePath.variable
  public static let socketVariable = "MULTISHELL_SOCKET"
  /// The app's own pid, where the helper's walk up from a prompt stops; see
  /// Docs/design/agents/reports-and-hooks.md.
  public static let appPIDVariable = "MULTISHELL_APP_PID"
  /// Ours, for a shell's integration to put back in front once a login
  /// profile's `path_helper` has moved `/etc/paths` ahead; terminals/sessions.md.
  public static let leadingPathVariable = "MULTISHELL_LEADING_PATH"

  /// Every variable naming the pane a process was started in, or what it was started for.
  static let paneVariableNames =
    [
      paneIDVariable, tabIDVariable, worktreeIDVariable, socketVariable, appPIDVariable,
      AgentCatalogue.taskVariable,
    ] + WorktreePlaceholder.allCases.map(\.variable)

  /// `bundle` names the helper's and the app's directories, where PATH is
  /// written whole: the engine reads an embedder's after its own append.
  public static func variables(
    for session: TerminalSession,
    socket: URL,
    bundle: BundleDirectories? = nil,
    inheritedPath: String? = ProcessInfo.processInfo.environment["PATH"],
  ) -> [String: String] {
    var variables = [
      paneIDVariable: session.id.uuidString,
      worktreeIDVariable: ControlID.worktree(session.worktreeID),
      worktreePathVariable: session.workingDirectory.path,
      socketVariable: socket.path,
      appPIDVariable: String(ProcessInfo.processInfo.processIdentifier),
    ]
    if let tab = session.tabID { variables[tabIDVariable] = tab.uuidString }
    if let port = session.port { variables[WorktreePlaceholder.port.variable] = String(port) }
    if let bundle {
      variables["PATH"] = searchPath(inheritedPath, leadingWith: bundle)
      variables[leadingPathVariable] = leadingEntries(of: bundle).joined(separator: ":")
    }
    variables.merge(ShellLaunch.zshEnvironment(forShell: session.shellPath)) { current, _ in
      current
    }
    return variables
  }
}
