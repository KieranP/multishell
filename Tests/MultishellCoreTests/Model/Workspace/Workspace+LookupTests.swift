import Foundation
import Testing

@testable import MultishellCore

@Suite @MainActor
struct WorkspaceLookupTests {
  @Test func theCheckedOutBranchesAreEveryWorktreesButADetachedOnes() {
    let (store, project, main) = demoStore()
    let feature = Worktree(
      folder: main.folder.appendingPathComponent("feature"),
      projectID: project.id,
      head: "b",
      branch: "feature",
    )
    let detached = Worktree(
      folder: main.folder.appendingPathComponent("detached"),
      projectID: project.id,
      head: "c",
      branch: nil,
    )
    store.replaceWorktrees([main, feature, detached], forProject: project.id)

    #expect(store.workspace.checkedOutBranches(of: project.id) == ["main", "feature"])
  }

  @Test func anotherProjectsBranchesAreNotCheckedOutHere() {
    let (store, _, _) = demoStore()
    let other = store.addProject(at: URL(fileURLWithPath: "/repos/other"))

    #expect(store.workspace.checkedOutBranches(of: other.id).isEmpty)
  }

  @Test func theNextAndPreviousTabWrapAndALoneTabHasNone() {
    let (store, _, worktree) = demoStore()
    let firstTab = store.openTab(in: worktree.id)!
    let secondTab = store.openTab(in: worktree.id)!

    #expect(store.workspace.neighbour(ofTab: secondTab.id, .next)?.id == firstTab.id)
    #expect(store.workspace.neighbour(ofTab: firstTab.id, .previous)?.id == secondTab.id)
    store.closeTab(secondTab.id)
    #expect(store.workspace.neighbour(ofTab: firstTab.id, .next) == nil)
  }

  @Test func tabCyclingStaysInsideItsGroup() {
    let (store, _, worktree) = demoStore()
    let a = store.openTab(in: worktree.id)!
    let b = store.openTab(in: worktree.id)!
    let c = store.openTab(in: worktree.id)!
    let first = store.workspace.groups(in: worktree.id)[0]
    store.moveTab(c.id, .after, toNewGroupOf: first.id)

    #expect(store.workspace.neighbour(ofTab: a.id, .next)?.id == b.id)
    #expect(store.workspace.neighbour(ofTab: b.id, .next)?.id == a.id, "wraps within the group")
    #expect(
      store.workspace.neighbour(ofTab: c.id, .next) == nil,
      "a group of one has nowhere to go",
    )
  }

  @Test func everyWorktreesTabsInOnePassMatchItsGroupsInStripOrder() {
    let (store, main, feature) = twoWorktreeStore()
    let a = store.openTab(in: main.id)!
    let b = store.openTab(in: main.id)!
    let c = store.openTab(in: main.id)!
    let elsewhere = store.openTab(in: feature.id)!
    let first = store.workspace.groups(in: main.id)[0]
    store.moveTab(a.id, .after, toNewGroupOf: first.id)

    let tabsByWorktree = store.workspace.workspaceTabsByWorktree()

    let perGroup = store.workspace.groups(in: main.id).flatMap { group in
      store.workspace.workspaceTabs(inGroup: group.id)
    }
    #expect(tabsByWorktree[main.id]?.map(\.id) == perGroup.map(\.id))
    #expect(tabsByWorktree[main.id]?.map(\.id) == [b.id, c.id, a.id])
    #expect(tabsByWorktree[feature.id]?.map(\.id) == [elsewhere.id])
  }

  @Test func twoTabsShareAGroupOnlyWhileBothAreInIt() {
    let (store, _, worktree) = demoStore()
    let a = store.openTab(in: worktree.id)!
    let b = store.openTab(in: worktree.id)!
    let first = store.workspace.groups(in: worktree.id)[0]
    #expect(store.workspace.sharedGroup(of: a.id, and: b.id) == first.id)

    store.moveTab(b.id, .after, toNewGroupOf: first.id)
    #expect(store.workspace.sharedGroup(of: a.id, and: b.id) == nil)
    #expect(store.workspace.sharedGroup(of: a.id, and: UUID()) == nil, "and a tab that has gone")
  }

  /// A file hand-edited to name no focused group, read before repair has
  /// run: the first group answers, so the worktree still draws a strip.
  @Test func aWorktreeWithNoFocusedGroupFallsBackToItsFirst() {
    let (store, _, worktree) = demoStore()
    let tab = store.openTab(in: worktree.id)!
    var workspace = store.workspace
    let first = workspace.groups(in: worktree.id)[0]
    workspace.focusedGroupByWorktree = [:]

    #expect(workspace.focusedGroup(in: worktree.id)?.id == first.id)
    #expect(workspace.activeTab(in: worktree.id)?.id == tab.id)

    workspace.focusedGroupByWorktree[worktree.id] = UUID()
    #expect(workspace.focusedGroup(in: worktree.id)?.id == first.id, "and a group that has gone")
  }
}
