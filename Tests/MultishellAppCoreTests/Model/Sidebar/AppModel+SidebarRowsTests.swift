import Foundation
import TestScratch
import Testing

@testable import MultishellAppCore
@testable import MultishellCore

@Suite @MainActor
struct AppModelSidebarRowsTests {
  @Test func thePanesListedAreTheTabsSessionsInOrderWithTheFocusedOneMarked() {
    let harness = Harness()
    harness.model.select(harness.main)
    harness.model.splitActivePane(.horizontal)
    let tab = harness.model.workspace.tabs(in: harness.main.id)[0]

    let panes = harness.model.sidebarPanes(of: harness.main)

    #expect(panes.map(\.id) == tab.sessionIDs)
    #expect(panes.map(\.isFocused) == tab.sessionIDs.map { $0 == tab.focusedSessionID })
    #expect(panes.map(\.position?.number) == [1, 2])
  }

  @Test func underARemovalPaneTheWorktreeListsNoPanes() {
    let harness = Harness()
    harness.model.select(harness.main)
    harness.model.splitActivePane(.horizontal)

    harness.model.worktreeOperations.begin(.removingWorktree, on: harness.main.id)

    #expect(harness.model.sidebarPanes(of: harness.main).isEmpty)
  }

  @Test func inAGridSplitPanesAreListedAndNumberedInTheOrderFocusNextWalks() throws {
    let harness = Harness()
    harness.model.select(harness.main)
    let topLeft = try #require(harness.model.tabInView?.focusedSessionID)
    harness.model.splitActivePane(.horizontal)
    let topRight = try #require(harness.model.tabInView?.focusedSessionID)
    harness.model.show(pane: topLeft)
    harness.model.splitActivePane(.vertical)
    let bottomLeft = try #require(harness.model.tabInView?.focusedSessionID)

    let panes = harness.model.sidebarPanes(of: harness.main)

    #expect(panes.map(\.id) == [topLeft, topRight, bottomLeft])
    #expect(panes.map(\.position?.number) == [1, 2, 3])
  }

  @Test func thePanesFollowTheStripsGroupByGroupOnceATabOpensInTheFirst() throws {
    let harness = Harness()
    harness.model.select(harness.main)
    harness.model.newTab()
    harness.model.moveActiveTabToNewGroup()
    let groups = harness.model.workspace.groups(in: harness.main.id)
    try #require(groups.count == 2)
    harness.model.focusGroup(groups[0].id)
    harness.model.newTab()

    let panes = harness.model.sidebarPanes(of: harness.main)

    let stripOrder: [TerminalSession.ID] = harness.model.workspace.groups(in: harness.main.id)
      .flatMap { group in harness.model.workspace.workspaceTabs(inGroup: group.id) }
      .flatMap { (tab: WorkspaceTab) -> [TerminalSession.ID] in
        guard case .terminal(let terminal) = tab else { return [] }
        return terminal.sessionIDs
      }
    #expect(panes.map(\.id) == stripOrder)
  }

  @Test func aTabListingASessionThatIsGoneGivesItsWorktreeOnlyThePanesItHas() throws {
    let harness = Harness()
    harness.model.select(harness.main)
    var workspace = harness.store.workspace
    let index = try #require(workspace.tabs.firstIndex { $0.worktreeID == harness.main.id })
    let session = workspace.tabs[index].focusedSessionID
    workspace.tabs[index].root = .split(
      axis: .horizontal,
      children: [.terminal(session), .terminal(UUID())],
      weights: [1, 1],
    )
    let root = Scratch.path("sidebar-panes")
    defer { Scratch.remove(root) }
    let store = WorkspaceStore(
      workspace: workspace,
      file: StateFile(fileURL: root.appendingPathComponent("state.json")),
    )
    let model = AppModel(
      store: store,
      host: FakeEngine(),
      coordinator: nil,
      watcher: FakeWatcher(),
      themesDirectory: harness.themes,
      reviewsDirectory: harness.reviews,
      dropsDirectory: harness.drops,
    )
    model.useScratchLoginEnvironment(home: root)
    model.select(harness.main, openingFirstTab: .never)

    #expect(model.sidebarWorktree(harness.main).panes.map(\.id) == [session])
  }

  @Test func aProjectsRowShowsItsWorktreesStateOnlyWhileTheyAreCollapsed() {
    let (harness, session) = Harness.withOnePane()
    harness.messageSource.send(
      SessionStateReport(state: .attention, sessionID: session.id)
    )
    let sessions = harness.model.sessionIDsByWorktree

    #expect(
      harness.model.projectRowState(harness.project.id, isExpanded: false, sessions: sessions)
        == .attention
    )
    #expect(
      harness.model.projectRowState(harness.project.id, isExpanded: true, sessions: sessions) == nil
    )
  }

  @Test func theHiddenRowShowsItsWorktreesStateOnlyWhileTheyAreCollapsed() throws {
    let harness = Harness()
    harness.model.select(harness.feature)
    let session = try #require(harness.model.workspace.sessions(in: harness.feature.id).first)
    harness.messageSource.send(SessionStateReport(state: .attention, sessionID: session.id))
    harness.model.select(harness.main)
    harness.model.setHidden(true, worktree: harness.feature)
    let sessions = harness.model.sessionIDsByWorktree

    #expect(
      harness.model.hiddenSectionRowState([harness.feature], isExpanded: false, sessions: sessions)
        == .attention
    )
    #expect(
      harness.model.hiddenSectionRowState([harness.feature], isExpanded: true, sessions: sessions)
        == nil
    )
  }

  @Test func aWorktreesRowSaysWhetherItIsNamedOrBeingRenamed() {
    let harness = Harness()
    #expect(!harness.model.sidebarWorktree(harness.feature).hasCustomName)

    harness.model.renameWorktree(harness.feature.id, to: "Spike")
    harness.model.beginRenamingWorktree(harness.main)

    #expect(harness.model.sidebarWorktree(harness.feature).customName == "Spike")
    #expect(harness.model.sidebarWorktree(harness.feature).hasCustomName)
    #expect(!harness.model.sidebarWorktree(harness.feature).isRenaming)
    #expect(harness.model.sidebarWorktree(harness.main).isRenaming)
  }

  @Test func onlyTheWorktreeInViewListsItsPanesInTheSidebar() {
    let harness = Harness()
    harness.model.select(harness.feature)
    #expect(harness.model.workspace.tabs(in: harness.feature.id).count == 1)
    harness.model.select(harness.main)
    harness.model.splitActivePane(.horizontal)
    harness.model.newTab()

    #expect(harness.model.sidebarPanes(of: harness.main).count == 3)
    #expect(harness.model.sidebarPanes(of: harness.feature).isEmpty, "its pane is not listed")

    harness.model.showAgentBoard()

    #expect(harness.model.sidebarPanes(of: harness.main).isEmpty)
  }
}
