import Foundation
import Testing

@testable import MultishellAppCore
@testable import MultishellCore
@testable import MultishellProcess

extension AppModelControlPanesTests {
  private func split(
    _ tab: UUID?,
    agentID: String? = nil,
    task: String? = nil,
    command: [String]? = nil,
  ) -> ControlRequest {
    .splitPane(
      SplitPaneOrder(
        axis: .horizontal,
        tabID: tab,
        agentID: agentID,
        task: task,
        command: command,
      )
    )
  }

  @Test func aSplitOfATabInAnotherWorktreeHappensThereAndLeavesTheViewAndEachFocusAlone()
    async throws
  {
    let harness = Harness()
    harness.model.select(harness.feature)
    let background = try #require(harness.model.workspace.activeTab(in: harness.feature.id))
    harness.model.select(harness.main)
    let focusedBefore = harness.engine.focused.last

    let reply = try #require(await harness.messageSource.ask(split(background.id)))

    let tab = try #require(harness.model.workspace.tab(background.id))
    let pane = try #require((reply.outputFields["pane"] as? String).flatMap(UUID.init))
    #expect(tab.sessionIDs == [background.focusedSessionID, pane])
    #expect(tab.focusedSessionID == background.focusedSessionID, "the user's pane keeps it")
    #expect(harness.model.workspace.selectedWorktreeID == harness.main.id)
    #expect(harness.engine.liveSessionIDs.contains(pane), "it runs out of view")
    #expect(harness.engine.focused.last == focusedBefore)
  }

  @Test func aSplitNamingAPaneSplitsThatPaneAndNotItsTabsFocusedOne() async throws {
    let harness = Harness()
    harness.model.select(harness.main)
    let tab = try #require(harness.model.workspace.activeTab(in: harness.main.id))
    let caller = tab.focusedSessionID
    harness.model.splitActivePane(.horizontal)
    let focused = try #require(harness.model.workspace.tab(tab.id)?.focusedSessionID)

    let reply = try #require(
      await harness.messageSource.ask(
        .splitPane(SplitPaneOrder(axis: .vertical, paneID: caller))
      )
    )

    let split = try #require(harness.model.workspace.tab(tab.id))
    let pane = try #require((reply.outputFields["pane"] as? String).flatMap(UUID.init))
    let besideCaller = PaneNode.split(
      axis: .vertical,
      children: [.terminal(caller), .terminal(pane)],
    )
    #expect(split.root == .split(axis: .horizontal, children: [besideCaller, .terminal(focused)]))
  }

  @Test func aSplitNamingAPaneThatIsGoneIsRefusedByItsID() async {
    let harness = Harness()
    harness.model.select(harness.main)
    let gone = UUID()

    let reply = await harness.messageSource.ask(
      .splitPane(SplitPaneOrder(axis: .vertical, paneID: gone))
    )

    #expect(reply == .refused(.noPane(id: gone)))
  }

  @Test func aSplitOfATabBehindAnotherInViewLeavesTheShownTabInFront() async throws {
    let harness = Harness()
    let behind = harness.openBackgroundTab()
    let shown = try #require(harness.model.workspace.activeTab(in: harness.main.id))

    _ = await harness.messageSource.ask(split(behind.id))

    let split = try #require(harness.model.workspace.tab(behind.id))
    #expect(split.sessionIDs.count == 2)
    #expect(split.focusedSessionID == behind.focusedSessionID)
    #expect(harness.model.workspace.activeTab(in: harness.main.id)?.id == shown.id)
  }

  @Test func aSplitStartsTheAgentItNamesOnItsTask() async throws {
    let harness = Harness()
    harness.model.select(harness.main)

    let reply = try #require(
      await harness.messageSource.ask(split(nil, agentID: "claude", task: "fix it"))
    )

    let pane = try #require((reply.outputFields["pane"] as? String).flatMap(UUID.init))
    #expect(harness.model.workspace.session(pane)?.agentID == "claude")
    #expect(harness.engine.opened.last?.id == pane)
    #expect(harness.engine.opened.last?.command?.last?.contains("fix it") == true)
    #expect(harness.engine.focused.last == pane)
  }

  @Test func aSplitRunsItsCommandThroughTheLoginShell() async throws {
    let harness = Harness()
    harness.model.select(harness.main)

    let reply = try #require(
      await harness.messageSource.ask(split(nil, command: ["npm", "run", "dev"]))
    )

    let pane = try #require((reply.outputFields["pane"] as? String).flatMap(UUID.init))
    let opened = try #require(harness.engine.opened.last)
    #expect(opened.id == pane)
    #expect(
      opened.command?.last?.withoutLeadingPathStatement.hasPrefix("npm run dev\n") == true,
      "\(opened.command ?? [])",
    )
  }

  @Test func aSplitForAnAgentTheCatalogueLacksIsRefusedAndSplitsNothing() async throws {
    let harness = Harness()
    harness.model.select(harness.main)
    let tab = try #require(harness.model.workspace.activeTab(in: harness.main.id))

    let reply = await harness.messageSource.ask(split(tab.id, agentID: "bogus"))

    #expect(reply == .refused(.noAgent(id: "bogus")))
    #expect(harness.model.workspace.tab(tab.id)?.sessionIDs.count == 1)
  }

  @Test func aSplitOfATabThatIsGoneIsRefusedByItsID() async {
    let harness = Harness()
    harness.model.select(harness.main)
    let gone = UUID()

    #expect(await harness.messageSource.ask(split(gone)) == .refused(.noTab(id: gone)))
  }
}
