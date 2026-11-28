import Foundation
import MultishellCore
import MultishellGitKit

/// One open pane, as everything the board needs of it. Flattened so the
/// arrangement is testable without a workspace, a host or a clock.
public struct AgentBoardCard: Identifiable, Equatable, Sendable {
  /// What is at the pane's prompt. An agent is named by the catalogue; a
  /// shell by its own file name, which is all a shell has to say for itself.
  public enum Occupant: Equatable, Sendable {
    case agent(id: String, name: String)
    case shell(String)

    var name: String {
      switch self {
      case .agent(_, let name): name
      case .shell(let name): name
      }
    }

    /// The catalogue id, for the card's mark. `nil` is a shell, which keeps
    /// the terminal glyph.
    public var agentID: String? {
      if case .agent(let id, _) = self { return id }
      return nil
    }

    var isAgent: Bool {
      if case .agent = self { return true }
      return false
    }
  }

  public let id: TerminalSession.ID
  let tabID: TerminalTab.ID
  public let worktreeID: Worktree.ID
  public let occupant: Occupant
  /// What the tab strip calls this pane's tab, which for a shell running a
  /// command is usually the command.
  public let title: String
  public let projectName: String
  public let worktreeName: String
  /// `nil` for a pane with nothing to report, which is what Idle means.
  public let state: SessionState?
  /// When it entered that state, absent for a pane that has never left it.
  let since: Date?
  let note: SessionNote?
  public let status: WorktreeStatus?
  /// The workers the occupant has out, oldest first. Empty is no chip.
  public internal(set) var workers: [Worker] = []
  /// `nil` for a tab with one pane.
  public internal(set) var position: PanePosition?
  /// Runs a project action, which the board lists as it lists an agent
  /// (Docs/design/actions.md).
  public internal(set) var isAction = false
  /// The worktree's name is one the user gave it, not its branch, so it is not cut at a `/`.
  public internal(set) var hasCustomName = false

  var lane: AgentBoardLane { AgentBoardLane.of(state) }

  /// The state the card draws a dot for, `nil` where its column already says
  /// it: only a failure, waiting in the Waiting column, keeps a dot.
  public var dotState: SessionState? {
    let shown = state.shownState
    return shown == lane.headerState ? nil : shown
  }
}
