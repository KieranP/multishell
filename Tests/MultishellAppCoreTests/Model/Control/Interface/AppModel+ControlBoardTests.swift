import Foundation
import Testing

@testable import MultishellAppCore
@testable import MultishellCore

@Suite @MainActor
struct AppModelControlBoardTests {
  @Test func theBoardIsListedByColumnWithEachCardByPaneAndWorktreeID() async throws {
    let harness = Harness()
    harness.model.setShowsAllTerminals(true)
    let tab = harness.openBackgroundTab()
    harness.messageSource.send(
      SessionStateReport(state: .attention, sessionID: tab.focusedSessionID)
    )

    let reply = try #require(await harness.messageSource.ask(.listBoard))

    #expect(reply.outputFields["showsAllTerminals"] as? Bool == true)
    let columns = try #require(reply.outputFields["columns"] as? [[String: Any]])
    #expect(columns.compactMap { $0["lane"] as? String } == ["waiting", "working", "done", "idle"])
    let waiting = try #require(columns.first?["cards"] as? [[String: Any]])
    #expect(waiting.compactMap { $0["pane"] as? String } == [tab.focusedSessionID.uuidString])
    #expect(waiting.first?["worktree"] as? String == ControlID.worktree(tab.worktreeID))
    #expect(waiting.first?["project"] as? String == ControlID.project(harness.project.id))
    #expect(waiting.first?["projectName"] as? String == harness.project.name)
    #expect(waiting.first?["state"] as? String == "attention")
  }

  @Test func aCardsWorkerCountIsEveryWorkerOutPastTheRosterLimit() async throws {
    let harness = Harness()
    harness.model.setShowsAllTerminals(true)
    let tab = harness.openBackgroundTab()
    let workersOut = SessionStateReport.rosterCapacity + 3
    for index in 0..<workersOut {
      harness.messageSource.send(
        SessionStateReport(
          state: .running,
          sessionID: tab.focusedSessionID,
          agentID: "claude",
          worker: WorkerReport(id: "w\(index)", phase: .started, type: "Explore"),
        )
      )
    }

    let reply = try #require(await harness.messageSource.ask(.listBoard))

    let columns = try #require(reply.outputFields["columns"] as? [[String: Any]])
    let cards = columns.flatMap { $0["cards"] as? [[String: Any]] ?? [] }
    let card = cards.first { $0["pane"] as? String == tab.focusedSessionID.uuidString }
    #expect(card?["workerCount"] as? Int == workersOut)
  }

  @Test func anActionsCardIsListedAsAnAction() async throws {
    let harness = Harness.withServeAction()
    harness.model.runAction(named: ProjectAction.serve.name, in: harness.main)
    harness.model.showAgentBoard()

    let reply = try #require(await harness.messageSource.ask(.listBoard))

    let columns = try #require(reply.outputFields["columns"] as? [[String: Any]])
    let cards = columns.flatMap { $0["cards"] as? [[String: Any]] ?? [] }
    #expect(cards.map { $0["isAction"] as? Bool } == [true])
  }
}
