import Foundation

/// What an agent's flags or custom command may stand in for, written
/// `{{branch}}`; see Docs/design/agents/launch-arguments.md. An editor line has only `{path}`.
public enum WorktreePlaceholder: String, CaseIterable, Sendable {
  /// The branch, or the short SHA when detached.
  case branch
  /// The first port of the worktree's block, with no value where it has none.
  case port
  /// The repository's folder name.
  case projectName = "project"
  /// The repository root.
  case projectPath = "project_path"
  /// What the sidebar calls the worktree: the user's name for it, else its
  /// branch.
  case worktreeName = "worktree"
  /// The worktree's directory.
  case worktreePath = "worktree_path"

  var token: String { "{{\(rawValue)}}" }

  /// What a custom command or an action reads the value from, and the hook
  /// variable meaning the same.
  public var variable: String {
    switch self {
    case .branch: "MULTISHELL_BRANCH"
    case .worktreeName: "MULTISHELL_WORKTREE_NAME"
    case .worktreePath: "MULTISHELL_WORKTREE_PATH"
    case .projectName: "MULTISHELL_PROJECT_NAME"
    case .projectPath: "MULTISHELL_PROJECT_PATH"
    case .port: "MULTISHELL_PORT"
    }
  }

  /// `worktreeName` and `port` are what the workspace says, `displayName(of:)`
  /// and `port(of:)`, which the worktree record cannot answer on its own.
  public static func values(
    project: Project,
    worktree: Worktree,
    worktreeName: String,
    port: Int?,
  ) -> [Self: String] {
    var values: [Self: String] = [:]
    for placeholder in allCases {
      values[placeholder] =
        switch placeholder {
        case .branch: worktree.branch ?? worktree.name
        case .worktreeName: worktreeName
        case .worktreePath: worktree.folder.path
        case .projectName: project.name
        case .projectPath: project.folder.path
        case .port: port.map(String.init)
        }
    }
    return values
  }
}
