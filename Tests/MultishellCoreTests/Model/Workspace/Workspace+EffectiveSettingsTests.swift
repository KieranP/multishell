import Foundation
import Testing

@testable import MultishellCore

/// Each setting resolves project-over-global; the forms edit the override, and every
/// reader goes through these.
@Suite
struct WorkspaceEffectiveSettingsTests {
  private func project(
    order: WorktreeSortOrder? = nil,
    showsActiveFirst: Bool? = nil,
  ) -> Project {
    var project = Project(folder: URL(fileURLWithPath: "/w/demo"))
    project.settings = ProjectSettings(
      worktreeSortOrder: order,
      showsActiveWorktreesFirst: showsActiveFirst,
    )
    return project
  }

  @Test func aProjectWithNoOverrideFollowsTheGlobal() {
    var workspace = Workspace()
    workspace.worktreeSortOrder = .createdOldestFirst
    workspace.showsActiveWorktreesFirst = true

    #expect(workspace.effectiveWorktreeSortOrder(for: project()) == .createdOldestFirst)
    #expect(workspace.showsActiveWorktreesFirst(for: project()))
  }

  @Test func aProjectsOwnChoiceWins() {
    var workspace = Workspace()
    workspace.worktreeSortOrder = .createdOldestFirst
    workspace.showsActiveWorktreesFirst = true
    let overridden = project(order: .committedNewestFirst, showsActiveFirst: false)

    #expect(workspace.effectiveWorktreeSortOrder(for: overridden) == .committedNewestFirst)
    #expect(!workspace.showsActiveWorktreesFirst(for: overridden))
  }

  /// An override that says "off" is not the same as no override: without
  /// this, turning the global on would drag every project with it.
  @Test func anOverrideThatMatchesTheOldGlobalStillHolds() {
    var workspace = Workspace()
    let overridden = project(order: .alphabetical, showsActiveFirst: false)
    workspace.worktreeSortOrder = .createdNewestFirst
    workspace.showsActiveWorktreesFirst = true

    #expect(workspace.effectiveWorktreeSortOrder(for: overridden) == .alphabetical)
    #expect(!workspace.showsActiveWorktreesFirst(for: overridden))
  }

  @Test func theGlobalFlagsAreThoseOfTheAgentTheProjectRuns() {
    var workspace = Workspace()
    workspace.preferredAgentID = "claude"
    workspace.agentFlags = ["claude": "--resume", "codex": "--yolo"]
    var project = project()

    #expect(workspace.globalAgentFlags(for: project) == "--resume")
    project.settings.preferredAgentID = "codex"
    #expect(workspace.globalAgentFlags(for: project) == "--yolo")
    project.settings.agentFlags = "--own"
    #expect(workspace.globalAgentFlags(for: project) == "--yolo", "its own line is not global")
  }

  @Test func noAgentOrNoLineForItHasNoGlobalFlags() {
    var workspace = Workspace()
    workspace.agentFlags = ["codex": "--yolo"]
    #expect(workspace.globalAgentFlags(for: project()).isEmpty)
    workspace.preferredAgentID = "claude"
    #expect(workspace.globalAgentFlags(for: project()).isEmpty)
  }

  @Test func aProjectsFlagsOverrideTheGlobalOnesForItsAgent() {
    let project = Project(folder: URL(fileURLWithPath: "/repos/a"))
    var workspace = Workspace()
    workspace.preferredAgentID = AgentCatalogue.claudeID
    workspace.agentFlags = ["claude": "--model opus", "codex": "--full-auto"]

    #expect(workspace.effectiveAgentFlags(for: project, agent: "claude") == "--model opus")
    #expect(workspace.effectiveAgentFlags(for: project, agent: "codex") == "--full-auto")
    #expect(
      workspace.effectiveAgentFlags(for: project, agent: "opencode") == "",
      "nothing stored",
    )

    let quiet = Project(folder: project.folder, settings: ProjectSettings(agentFlags: ""))
    #expect(quiet.settings.agentFlags != nil, "blank is an override, not an absent key")
    #expect(
      workspace.effectiveAgentFlags(for: quiet, agent: "claude") == "",
      "a project can run the agent bare under a global that passes flags",
    )

    let own = Project(
      folder: project.folder,
      settings: ProjectSettings(agentFlags: "--model haiku"),
    )
    #expect(workspace.effectiveAgentFlags(for: own, agent: "claude") == "--model haiku")
  }

  @Test func aProjectsFlagsOverrideNeverReachesAnAgentTheProjectDoesNotRun() {
    var workspace = Workspace()
    workspace.preferredAgentID = AgentCatalogue.claudeID
    workspace.agentFlags = ["claude": "--model opus"]
    let project = Project(
      folder: URL(fileURLWithPath: "/repos/a"),
      settings: ProjectSettings(preferredAgentID: "codex", agentFlags: "--full-auto"),
    )

    #expect(workspace.effectiveAgentFlags(for: project, agent: "codex") == "--full-auto")
    #expect(workspace.effectiveAgentFlags(for: project, agent: "claude") == "--model opus")
  }

  @Test func aWorkspaceResolvesAProjectsAgent() {
    var workspace = Workspace()
    workspace.preferredAgentID = "claude"
    let follows = Project(folder: URL(fileURLWithPath: "/a"))
    let optsOut = Project(
      folder: URL(fileURLWithPath: "/b"),
      settings: ProjectSettings(preferredAgentID: "none"),
    )
    let overrides = Project(
      folder: URL(fileURLWithPath: "/c"),
      settings: ProjectSettings(preferredAgentID: "codex"),
    )
    #expect(workspace.effectiveAgentID(for: follows) == "claude")
    #expect(workspace.effectiveAgentID(for: optsOut) == nil)
    #expect(workspace.effectiveAgentID(for: overrides) == "codex")
  }

  @Test func autoStartFollowsTheGlobalUnlessOverriddenAndNeedsAnAgent() {
    var workspace = Workspace()
    workspace.preferredAgentID = "claude"
    let follows = Project(folder: URL(fileURLWithPath: "/a"))
    let forcedOn = Project(
      folder: URL(fileURLWithPath: "/b"),
      settings: ProjectSettings(autoStartsAgent: true),
    )
    let forcedOff = Project(
      folder: URL(fileURLWithPath: "/c"),
      settings: ProjectSettings(autoStartsAgent: false),
    )
    let noAgent = Project(
      folder: URL(fileURLWithPath: "/d"),
      settings: ProjectSettings(preferredAgentID: "none", autoStartsAgent: true),
    )

    #expect(!workspace.autoStartsAgent(for: follows), "global off")
    #expect(workspace.autoStartsAgent(for: forcedOn))
    #expect(!workspace.autoStartsAgent(for: noAgent), "nothing to start")

    workspace.autoStartsAgent = true
    #expect(workspace.autoStartsAgent(for: follows))
    #expect(!workspace.autoStartsAgent(for: forcedOff))
  }

  @Test func sendingConflictsFollowsTheGlobalUnlessOverriddenAndNeedsAnAgent() {
    var workspace = Workspace()
    workspace.preferredAgentID = "claude"
    let follows = Project(folder: URL(fileURLWithPath: "/a"))
    let forcedOn = Project(
      folder: URL(fileURLWithPath: "/b"),
      settings: ProjectSettings(sendsConflictsToPreferredAgent: true),
    )
    let forcedOff = Project(
      folder: URL(fileURLWithPath: "/c"),
      settings: ProjectSettings(sendsConflictsToPreferredAgent: false),
    )
    let noAgent = Project(
      folder: URL(fileURLWithPath: "/d"),
      settings: ProjectSettings(preferredAgentID: "none", sendsConflictsToPreferredAgent: true),
    )

    #expect(!workspace.sendsConflictsToPreferredAgent(for: follows), "off by default")
    #expect(workspace.sendsConflictsToPreferredAgent(for: forcedOn))
    #expect(!workspace.sendsConflictsToPreferredAgent(for: noAgent), "no agent to send to")

    workspace.sendsConflictsToPreferredAgent = true
    #expect(workspace.sendsConflictsToPreferredAgent(for: follows))
    #expect(!workspace.sendsConflictsToPreferredAgent(for: forcedOff))
  }

  @Test func anAgentSwitchOnInAllProjectsCountsAsOffWithNoGlobalAgent() {
    var workspace = Workspace()
    workspace.autoStartsAgent = true
    workspace.autoStartsAgentOnCreate = true
    workspace.sendsConflictsToPreferredAgent = true
    let ownAgent = Project(
      folder: URL(fileURLWithPath: "/a"),
      settings: ProjectSettings(preferredAgentID: "codex"),
    )
    let ownAgentOverriding = Project(
      folder: URL(fileURLWithPath: "/b"),
      settings: ProjectSettings(preferredAgentID: "codex", sendsConflictsToPreferredAgent: true),
    )

    #expect(!workspace.autoStartsAgent(for: ownAgent))
    #expect(!workspace.autoStartsAgentOnCreate(for: ownAgent))
    #expect(!workspace.sendsConflictsToPreferredAgent(for: ownAgent))
    #expect(!workspace.sendsConflictsToPreferredAgentGlobally)
    #expect(workspace.sendsConflictsToPreferredAgent(for: ownAgentOverriding))

    workspace.preferredAgentID = "claude"

    #expect(workspace.autoStartsAgent(for: ownAgent))
    #expect(workspace.sendsConflictsToPreferredAgentGlobally)
  }

  @Test func autoStartOnCreationIsAskedApartFromAutoStartOnTabOpen() {
    var workspace = Workspace()
    workspace.preferredAgentID = "claude"
    workspace.autoStartsAgentOnCreate = true
    let follows = Project(folder: URL(fileURLWithPath: "/a"))
    let forcedOff = Project(
      folder: URL(fileURLWithPath: "/b"),
      settings: ProjectSettings(autoStartsAgentOnCreate: false),
    )
    let noAgent = Project(
      folder: URL(fileURLWithPath: "/c"),
      settings: ProjectSettings(preferredAgentID: "none"),
    )

    #expect(workspace.autoStartsAgentOnCreate(for: follows))
    #expect(!workspace.autoStartsAgent(for: follows), "the tab-open setting is still off")
    #expect(!workspace.autoStartsAgentOnCreate(for: forcedOff))
    #expect(!workspace.autoStartsAgentOnCreate(for: noAgent), "nothing to start")
  }

  @Test func aWorkspaceResolvesAProjectsShellThroughItsOverride() {
    var workspace = Workspace()
    workspace.preferredShellID = "/bin/bash"
    let plain = Project(folder: URL(fileURLWithPath: "/repos/a"))
    let fish = Project(
      folder: URL(fileURLWithPath: "/repos/b"),
      settings: ProjectSettings(preferredShellID: "/usr/local/bin/fish"),
    )
    let login = Project(
      folder: URL(fileURLWithPath: "/repos/c"),
      settings: ProjectSettings(preferredShellID: ShellChoice.loginShellID),
    )
    #expect(workspace.effectiveShellPath(for: plain) == "/bin/bash")
    #expect(workspace.effectiveShellPath(for: fish) == "/usr/local/bin/fish")
    #expect(workspace.effectiveShellPath(for: login) == nil)

    workspace.preferredShellID = ShellChoice.customID
    workspace.customShellPath = "/opt/homebrew/bin/nu"
    #expect(workspace.effectiveShellPath(for: plain) == "/opt/homebrew/bin/nu")
    #expect(workspace.effectiveShellPath(for: fish) == "/usr/local/bin/fish")
  }
}
