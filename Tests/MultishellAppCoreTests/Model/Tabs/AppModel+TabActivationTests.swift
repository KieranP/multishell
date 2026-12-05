import Testing

@testable import MultishellAppCore
@testable import MultishellCore

@Suite @MainActor
struct AppModelTabActivationTests {
  @Test func nextAndPreviousTabWrapAtEitherEndOfTheStrip() throws {
    let harness = Harness()
    harness.model.select(harness.main)
    harness.model.newTab()
    harness.model.newTab()
    let tabs = harness.model.workspace.tabs(in: harness.main.id).map(\.id)
    try #require(tabs.count == 3)
    #expect(harness.model.tabInView?.id == tabs[2])

    harness.model.activateNextTab()
    #expect(harness.model.tabInView?.id == tabs[0])

    harness.model.activatePreviousTab()
    #expect(harness.model.tabInView?.id == tabs[2])

    harness.model.activatePreviousTab()
    #expect(harness.model.tabInView?.id == tabs[1])
  }

  @Test func aPaneUnderARemovalPaneIsNeverFocused() throws {
    let harness = Harness()
    harness.model.select(harness.main)
    harness.model.splitActivePane(.horizontal)
    let tab = try #require(harness.model.tabInView)
    let other = try #require(tab.sessionIDs.first { $0 != tab.focusedSessionID })
    harness.model.worktreeOperations.begin(.removingWorktree, on: harness.main.id)

    harness.model.show(pane: other)

    #expect(harness.model.workspace.activeTab(in: harness.main.id)?.focusedSessionID != other)
  }

  @Test func noKeyActsOnTheTabsARemovalPaneHides() throws {
    let harness = Harness()
    harness.model.select(harness.main)
    harness.model.newTab()
    harness.model.newTab()
    harness.model.splitActivePane(.horizontal)
    harness.model.moveActiveTabToNewGroup()
    let tab = try #require(harness.model.workspace.activeTab(in: harness.main.id))
    let groups = harness.model.workspace.groups(in: harness.main.id).map(\.id)
    let focusedGroup = harness.model.workspace.focusedGroup(in: harness.main.id)?.id
    harness.model.worktreeOperations.begin(.removingWorktree, on: harness.main.id)

    harness.model.activateNextTab()
    harness.model.focusNextPane()
    harness.model.focusNextGroup()
    harness.model.moveActiveTabToNewGroup()
    harness.model.showFind()

    #expect(harness.model.workspace.activeTab(in: harness.main.id) == tab)
    #expect(harness.model.workspace.groups(in: harness.main.id).map(\.id) == groups)
    #expect(harness.model.workspace.focusedGroup(in: harness.main.id)?.id == focusedGroup)
    #expect(harness.model.findBarTargetIDs.isEmpty)
  }

  @Test func showingAPaneOfAWorktreeNotSelectedLeavesItsStripAsItWas() throws {
    let harness = Harness()
    let background = harness.openBackgroundTab()
    let shown = try #require(harness.model.workspace.activeTab(in: harness.main.id))
    harness.model.select(harness.feature)

    harness.model.show(pane: background.focusedSessionID)

    #expect(harness.model.workspace.activeTab(in: harness.main.id)?.id == shown.id)
  }

  @Test func showingAPaneUnderACoverLeavesTheKeyboardWhereItWas() throws {
    let harness = Harness()
    let background = harness.openBackgroundTab()
    harness.model.showAgentBoard()
    let focusesBefore = harness.engine.focused.count

    harness.model.show(pane: background.focusedSessionID)

    #expect(harness.engine.focused.count == focusesBefore)
  }

  @Test func aPaneShownFromItsRowBecomesTheFocusedPaneOfTheTabInView() {
    let harness = Harness()
    let first = harness.openBackgroundTab()

    harness.model.show(pane: first.focusedSessionID)

    #expect(harness.model.tabInView?.id == first.id)
    #expect(harness.engine.focused.last == first.focusedSessionID)
  }
}
