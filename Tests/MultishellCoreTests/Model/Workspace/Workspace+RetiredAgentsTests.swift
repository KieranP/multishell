import Foundation
import TestScratch
import Testing

@testable import MultishellCore

@Suite
struct WorkspaceRetiredAgentsTests {
  @Test(arguments: [("aider", nil), (nil, "aider")] as [(String?, String?)])
  func aRetiredAgentsProjectFlagsGoWithIt(projectAgent: String?, globalAgent: String?) {
    var project = Project(folder: URL(fileURLWithPath: "/repos/demo"))
    project.settings.preferredAgentID = projectAgent
    project.settings.agentFlags = "--yes-always"
    var workspace = Workspace()
    workspace.projects = [project]
    workspace.preferredAgentID = globalAgent

    workspace.forgetRetiredAgents()
    workspace.preferredAgentID = AgentCatalogue.claudeID

    #expect(workspace.effectiveAgentFlags(for: workspace.projects[0], agent: "claude") == "")
  }

  @Test func anAgentNoLongerInTheCatalogueIsForgottenWhereverItWasStored() {
    var project = Project(folder: URL(fileURLWithPath: "/repos/demo"))
    project.settings.preferredAgentID = "cursor-agent"
    let worktree = Worktree(
      folder: project.folder,
      projectID: project.id,
      head: "a",
      branch: "main",
      isPrimary: true,
    )
    var retired = TerminalSession(
      worktreeID: worktree.id,
      workingDirectory: worktree.folder,
      title: "aider",
    )
    retired.agentID = "aider"
    var kept = TerminalSession(
      worktreeID: worktree.id,
      workingDirectory: worktree.folder,
      title: "claude",
    )
    kept.agentID = AgentCatalogue.claudeID
    var workspace = Workspace()
    workspace.projects = [project]
    workspace.worktrees = [worktree]
    workspace.sessions = [retired, kept]
    workspace.preferredAgentID = "aider"

    workspace.forgetRetiredAgents()

    #expect(workspace.sessions.map(\.agentID) == [nil, AgentCatalogue.claudeID])
    #expect(workspace.preferredAgentID == nil)
    #expect(workspace.projects[0].settings.preferredAgentID == nil)
  }

  @Test func aRetiredAgentsTabIsTitledAsAPlainShell() {
    let folder = URL(fileURLWithPath: "/repos/demo")
    let worktree = Worktree(
      folder: folder,
      projectID: folder.path,
      head: "a",
      branch: "main",
      isPrimary: true,
    )
    var retired = TerminalSession(
      worktreeID: worktree.id,
      workingDirectory: worktree.folder,
      title: "Aider",
    )
    retired.agentID = "aider"
    var kept = TerminalSession(
      worktreeID: worktree.id,
      workingDirectory: worktree.folder,
      title: "Claude Code",
    )
    kept.agentID = AgentCatalogue.claudeID
    var workspace = Workspace()
    workspace.sessions = [retired, kept]

    workspace.forgetRetiredAgents()

    #expect(workspace.sessions.map(\.title) == ["", "Claude Code"])
    #expect(workspace.sessions[0].displayTitle == t("tab.shell"))
  }

  @Test @MainActor func aStoreRestoredFromAFileNamingARetiredAgentForgetsIt() throws {
    let file = Scratch.statePath("retired")
    defer { Scratch.remove(file.deletingLastPathComponent()) }
    var workspace = Workspace()
    workspace.preferredAgentID = "aider"
    let stateFile = StateFile(fileURL: file)
    try stateFile.save(workspace)

    let restored = WorkspaceStore.restored(from: stateFile)

    #expect(restored.loadError == nil)
    #expect(restored.store.workspace.preferredAgentID == nil)
  }

  @Test func aRetiredRenameAgentFallsBackToTheProjectsAgent() {
    var workspace = Workspace()
    workspace.renameAgentID = "aider"
    workspace.renameModel = "gpt-4"
    workspace.renameEffort = "high"

    workspace.forgetRetiredAgents()

    #expect(workspace.renameAgentID == nil)
    #expect(workspace.renameModel == nil && workspace.renameEffort == nil)
  }
}
