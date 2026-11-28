import Foundation

/// What a terminal should be, not a running process, which lives behind
/// `TerminalHost`. No natural key, so it carries a generated id.
public struct TerminalSession: Identifiable, Codable, Hashable, Sendable {
  /// `shellOverride`, `port` and `tabID` are left out on purpose; see their doc comments.
  enum CodingKeys: String, CodingKey {
    case id, worktreeID, workingDirectory, title, command, agentID, agentConversationID, actionName
  }

  public let id: UUID
  public internal(set) var worktreeID: Worktree.ID
  public internal(set) var workingDirectory: URL
  public internal(set) var title: String
  /// `nil` runs the user's login shell.
  public var command: [String]?
  /// The agent this tab was opened for. The command line is built when the
  /// shell starts, so a saved tab resumes and a new install applies.
  public internal(set) var agentID: String?
  /// The conversation that agent last reported, which a relaunch resumes by id:
  /// its own resume flag takes the latest, so two tabs of it came back as one.
  public internal(set) var agentConversationID: String?
  /// The project action this tab runs. Only a run asked for this time starts
  /// it, so a relaunch opens a shell here; see Docs/design/actions.md.
  public internal(set) var actionName: String?
  /// The shell to run when `command` is nil. Runtime only, never saved: a
  /// relaunched tab reads the setting again.
  public var shellOverride: String?
  /// The worktree's port as the shell starts. Runtime only, for the reason
  /// `shellOverride` is, so a shell keeps it until reopened.
  public var port: Int?
  /// The tab holding it as the shell starts, the store's own record being the
  /// tab's. Runtime only; a pane never changes tab, so the shell's stays true.
  public var tabID: TerminalTab.ID?

  /// A plain shell's title is saved empty and put in words here, or a tab
  /// saved under one language kept that language's word under the next.
  public var displayTitle: String { title.isEmpty ? t("tab.shell") : title }

  /// What the session runs as: the chosen shell, else `$SHELL`.
  public var shellPath: String {
    shellOverride ?? ShellChoice.loginShellPath()
  }

  init(
    worktreeID: Worktree.ID,
    workingDirectory: URL,
    title: String,
    command: [String]? = nil,
    agentID: String? = nil,
    actionName: String? = nil,
    shellOverride: String? = nil,
  ) {
    self.id = UUID()
    self.worktreeID = worktreeID
    self.workingDirectory = workingDirectory.standardizedFileURL
    self.title = title
    self.command = command
    self.agentID = agentID
    self.actionName = actionName
    self.shellOverride = shellOverride
  }
}
