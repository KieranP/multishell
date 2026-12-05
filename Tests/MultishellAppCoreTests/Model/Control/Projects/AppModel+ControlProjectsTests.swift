import Foundation
import TestSupport
import Testing

@testable import MultishellAppCore
@testable import MultishellCore
@testable import MultishellGitKit

@Suite @MainActor
struct AppModelControlProjectsTests {
  @Test func theListNamesEachProjectByItsIDBesideItsPath() async throws {
    let harness = Harness()

    let reply = try #require(await harness.messageSource.ask(.listProjects))

    let projects = try #require(reply.outputObject as? [[String: Any]])
    #expect(projects.compactMap { $0["id"] as? String } == [ControlID.project(harness.project.id)])
    #expect(projects.first?["path"] as? String == harness.project.id)
    #expect(projects.first?["worktreeCount"] as? Int == 2)
  }

  @Test func removingAProjectClosesItsShellsWithNoDialogButNotOverAWorkingAgent() async throws {
    let (harness, session) = Harness.withOnePane()
    harness.messageSource.send(
      SessionStateReport(state: .running, sessionID: session.id)
    )
    let id = ControlID.project(harness.project.id)

    #expect(
      await harness.messageSource.ask(.removeProject(id: id, force: false))
        == .refused(.agentWorking)
    )
    #expect(harness.model.workspace.projects.count == 1)

    #expect(await harness.messageSource.ask(.removeProject(id: id, force: true)) == .done)
    #expect(harness.model.workspace.projects.isEmpty)
    #expect(harness.model.pendingProjectRemoval == nil)
    #expect(harness.engine.closed == [session.id])
  }

  @Test func removingACopyIsNotRefusedOverAnAgentInAPathTheOriginalKeeps() async throws {
    let (harness, session) = Harness.withOnePane()
    harness.messageSource.send(
      SessionStateReport(state: .running, sessionID: session.id)
    )
    let copyPath = harness.root.appending(path: "copy")
    try FileManager.default.createDirectory(at: copyPath, withIntermediateDirectories: true)
    let copy = harness.store.addProject(at: copyPath)
    harness.store.replaceWorktrees(
      [Worktree(folder: harness.main.folder, projectID: copy.id, head: "a", branch: "main")],
      forProject: copy.id,
    )

    #expect(
      await harness.messageSource.ask(.removeProject(id: ControlID.project(copy.id), force: false))
        == .done
    )
    #expect(harness.model.workspace.sessions.contains { $0.id == session.id })
    #expect(harness.engine.closed.isEmpty)
  }

  @Test func removingAProjectWhoseRemovalDialogIsUpTakesTheDialogDown() async throws {
    let harness = Harness()
    harness.model.requestProjectRemoval(harness.project, from: .workspace)
    let id = ControlID.project(harness.project.id)

    #expect(await harness.messageSource.ask(.removeProject(id: id, force: true)) == .done)
    #expect(harness.model.pendingProjectRemoval == nil)
  }

  @Test func removingAProjectOutOfViewLeavesTheKeyboardWhereItWas() async throws {
    let harness = Harness()
    let other = harness.store.addProject(at: URL(fileURLWithPath: "/repos/elsewhere"))
    harness.model.select(harness.main)
    harness.model.openQuickSwitcher(.all)

    #expect(
      await harness.messageSource.ask(
        .removeProject(id: ControlID.project(other.id), force: false)
      ) == .done
    )
    #expect(harness.model.workspace.project(other.id) == nil)
    #expect(harness.model.quickSwitcher != nil)
  }

  @Test func addingAFolderInARepositoryAddsTheRepository() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let other = harness.root.appendingPathComponent("other", isDirectory: true)
    try await TestRepository.initialise(at: other, withFirstCommit: true)
    let folder = other.appendingPathComponent("src", isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)

    let reply = await harness.model.answer(.addProject(path: folder.path))

    #expect(
      reply.outputFields["id"] as? String
        == harness.model.workspace.projects.last.map { ControlID.project($0.id) }
    )
    #expect(harness.model.workspace.projects.count == 2)
    let added = try #require(harness.model.workspace.projects.last)
    #expect(added.folder.resolvingSymlinksInPath() == other.resolvingSymlinksInPath())
  }

  @Test func addingAFolderInNoRepositoryAnswersWithTheAlertAndLeavesNoneStanding() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let plain = harness.root.appendingPathComponent("plain", isDirectory: true)
    try FileManager.default.createDirectory(at: plain, withIntermediateDirectories: true)

    let reply = await harness.model.answer(.addProject(path: plain.path))

    guard case .alert(let title, _)? = reply.refusal else {
      Issue.record("not an alert: \(reply)")
      return
    }
    #expect(!title.isEmpty)
    #expect(harness.model.presentedError == nil)
    #expect(harness.model.workspace.projects.count == 1)
  }

  @Test func collapsingAndExpandingSetTheRowAsItsChevronDoes() async {
    let harness = Harness()
    let id = ControlID.project(harness.project.id)

    let collapsed = await harness.messageSource.ask(.setProjectExpanded(id: id, expanded: false))
    let collapsedAgain = await harness.messageSource.ask(
      .setProjectExpanded(id: id, expanded: false)
    )
    #expect(!harness.project.isExpanded)
    let expanded = await harness.messageSource.ask(.setProjectExpanded(id: id, expanded: true))

    #expect([collapsed, collapsedAgain, expanded] == [.done, .done, .done])
    #expect(harness.project.isExpanded)
  }

  @Test func aProjectMovesAboveOrBelowAnother() async throws {
    let harness = Harness()
    let other = harness.root.appendingPathComponent("other", isDirectory: true)
    try FileManager.default.createDirectory(at: other, withIntermediateDirectories: true)
    let added = harness.store.addProject(at: other)
    let original = harness.project.id

    let above = await harness.messageSource.ask(
      .moveProject(
        id: ControlID.project(added.id),
        placement: .above,
        anchor: ControlID.project(original),
      )
    )
    let orderAbove = harness.model.workspace.projects.map(\.id)
    let below = await harness.messageSource.ask(
      .moveProject(
        id: ControlID.project(added.id),
        placement: .below,
        anchor: ControlID.project(original),
      )
    )

    #expect([above, below] == [.done, .done])
    #expect(orderAbove == [added.id, original])
    #expect(harness.model.workspace.projects.map(\.id) == [original, added.id])
  }

  @Test func aMoveNamingNoProjectIsRefused() async {
    let harness = Harness()
    let id = ControlID.project(harness.project.id)

    let reply = await harness.messageSource.ask(
      .moveProject(id: id, placement: .below, anchor: "p-00000000")
    )

    #expect(reply == .refused(.noProject(id: "p-00000000")))
  }

  @Test func collapsingAProjectTheFilterHidesSetsTheFlagItKeepsAfter() async {
    let harness = Harness()
    harness.model.sidebarFilterText = "nothing-matches"
    let id = ControlID.project(harness.project.id)

    let reply = await harness.messageSource.ask(.setProjectExpanded(id: id, expanded: false))
    harness.model.sidebarFilterText = ""

    #expect(reply == .done)
    #expect(!harness.project.isExpanded)
  }

  @Test func aProjectMovedBesideItselfIsRefused() async {
    let harness = Harness()
    let id = ControlID.project(harness.project.id)

    let reply = await harness.messageSource.ask(
      .moveProject(id: id, placement: .below, anchor: id)
    )

    #expect(reply == .refused(.projectBesideItself(id: id)))
  }

  @Test func aFetchOrRefreshWithNoGitIsRefused() async {
    let harness = Harness()
    let id = ControlID.project(harness.project.id)

    let fetch = await harness.messageSource.ask(.fetchProject(id: id))
    let refresh = await harness.messageSource.ask(.refreshProject(id: id))

    #expect(fetch == .refused(.gitNotFound))
    #expect(refresh == .refused(.gitNotFound))
  }

  @Test func refreshingAProjectWhoseFolderIsGoneIsRefused() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let id = ControlID.project(harness.project.id)
    try FileManager.default.removeItem(at: harness.project.folder)

    let reply = await harness.model.answer(.refreshProject(id: id))

    #expect(reply == .refused(.projectFolderMissing(id: id)))
  }

  @Test func theHiddenSectionOpensAndClosesAsItsChevronDoes() async {
    let harness = Harness()
    harness.model.setHidden(true, worktree: harness.feature)
    let id = ControlID.project(harness.project.id)

    let expanded = await harness.messageSource.ask(
      .setHiddenSectionExpanded(id: id, expanded: true)
    )
    let expandedAgain = await harness.messageSource.ask(
      .setHiddenSectionExpanded(id: id, expanded: true)
    )
    let isExpandedAfterExpand = harness.model.sidebarEntries[0].isHiddenSectionExpanded
    let collapsed = await harness.messageSource.ask(
      .setHiddenSectionExpanded(id: id, expanded: false)
    )

    #expect([expanded, expandedAgain, collapsed] == [.done, .done, .done])
    #expect(isExpandedAfterExpand)
    #expect(!harness.model.sidebarEntries[0].isHiddenSectionExpanded)
  }

  @Test func aProjectWithNoHiddenWorktreeHasNoHiddenSectionToOpen() async {
    let harness = Harness()
    let id = ControlID.project(harness.project.id)

    let reply = await harness.messageSource.ask(.setHiddenSectionExpanded(id: id, expanded: true))

    #expect(reply == .refused(.noHiddenWorktrees(id: id)))
    #expect(harness.model.expandedHiddenSections.isEmpty)
  }
}
