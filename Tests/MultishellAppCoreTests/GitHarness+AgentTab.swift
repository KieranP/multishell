import Foundation
import Testing

@testable import MultishellAppCore
@testable import MultishellCore

extension GitHarness {
  /// Claude in a tab of its own there, reporting it is working where asked.
  func openAgentTab(in worktree: Worktree, working: Bool) throws -> TerminalSession {
    model.select(worktree)
    store.openTab(in: worktree.id, title: "claude", agentID: AgentCatalogue.claudeID)
    model.reconcileSessions(takingFocus: true)
    let session = try #require(
      model.workspace.sessions(in: worktree.id).first { $0.agentID != nil }
    )
    if working { model.receive(SessionStateReport(state: .running, sessionID: session.id)) }
    return session
  }
}
