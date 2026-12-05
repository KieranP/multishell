import Foundation
import TestScratch
import Testing

@testable import MultishellAppCore
@testable import MultishellCore
@testable import MultishellProcess

@Suite @MainActor
struct AppModelSessionLaunchTests {
  @Test func eachTabRunsTheShellInForceForItsProject() {
    let harness = Harness()
    let session = TerminalSession(
      worktreeID: harness.main.id,
      workingDirectory: harness.main.folder,
      title: "Shell",
    )
    #expect(harness.model.preparedForLaunch(session).shellPath == ShellChoice.loginShellPath())

    harness.model.setPreferredShell("/bin/bash")
    #expect(harness.model.preparedForLaunch(session).shellOverride == "/bin/bash")

    harness.model.setSettings(ProjectSettings(preferredShellID: "/bin/sh"), for: harness.project)
    #expect(
      harness.model.preparedForLaunch(session).shellOverride == "/bin/sh",
      "the project's override wins",
    )

    harness.model.setSettings(
      ProjectSettings(preferredShellID: ShellChoice.loginShellID),
      for: harness.project,
    )
    #expect(
      harness.model.preparedForLaunch(session).shellOverride == ShellChoice.loginShellPath(),
      "a project can step back to $SHELL under a global choice",
    )

    harness.model.select(harness.main)
    #expect(
      harness.engine.opened.last?.shellOverride == ShellChoice.loginShellPath(),
      "reaches the engine",
    )
    #expect(
      harness.model.workspace.sessions.allSatisfy { $0.shellOverride == nil },
      "never in the workspace",
    )
  }

  @Test func anAgentTabsFollowingShellIsTheChosenOne() {
    let harness = Harness()
    harness.model.setPreferredShell("/bin/sh")
    harness.model.setPreferredAgent(AgentCatalogue.customID)
    harness.model.setCustomAgentCommand("my-agent")
    let session = TerminalSession(
      worktreeID: harness.main.id,
      workingDirectory: harness.main.folder,
      title: "Agent",
      agentID: AgentCatalogue.customID,
    )

    let prepared = harness.model.preparedForLaunch(session)

    #expect(prepared.command?.last?.withoutLeadingPathStatement == "my-agent\nexec /bin/sh -l")
  }

  /// The flags are the user's, so they reach the command line whole, with
  /// `{{branch}}` standing for the tab's own worktree.
  @Test func anAgentTabCarriesTheFlagsWithItsPlaceholdersFilledIn() {
    let harness = Harness()
    harness.model.setPreferredShell("/bin/sh")
    harness.model.setPreferredAgent(AgentCatalogue.claudeID)
    harness.model.agentDetection = AgentDetection(found: [
      "claude": URL(fileURLWithPath: "/bin/claude")
    ])
    harness.model.setAgentFlags("--name={{branch}} --model opus", for: AgentCatalogue.claudeID)
    let session = TerminalSession(
      worktreeID: harness.feature.id,
      workingDirectory: harness.feature.folder,
      title: "Claude Code",
      agentID: AgentCatalogue.claudeID,
    )

    #expect(
      harness.model.preparedForLaunch(session).command?.last?.withoutLeadingPathStatement
        == "claude '--name=feature' --model opus\nexec /bin/sh -l"
    )

    harness.model.setSettings(ProjectSettings(agentFlags: "--model haiku"), for: harness.project)
    #expect(
      harness.model.preparedForLaunch(session).command?.last?.withoutLeadingPathStatement
        == "claude --model haiku\nexec /bin/sh -l",
      "the project's line replaces the global one",
    )

    harness.model.setSettings(ProjectSettings(agentFlags: ""), for: harness.project)
    #expect(
      harness.model.preparedForLaunch(session).command?.last?.withoutLeadingPathStatement
        == "claude\nexec /bin/sh -l",
      "blank runs it bare under a global that passes flags",
    )
  }

  @Test func aSessionStartsWithItsTabsIDInTheEnvironmentAndTheStoreKeepsNone() throws {
    let harness = Harness()
    harness.model.select(harness.main)
    let tab = try #require(harness.model.workspace.activeTab(in: harness.main.id))

    let opened = try #require(harness.engine.opened.last)

    #expect(opened.tabID == tab.id)
    #expect(
      SessionEnvironment.variables(for: opened, socket: URL(fileURLWithPath: "/s"))[
        "MULTISHELL_TAB_ID"
      ] == tab.id.uuidString
    )
    #expect(harness.model.workspace.sessions.allSatisfy { $0.tabID == nil })
  }

  @Test func aSessionStartsWithItsWorktreesPortInTheFlagsAndTheEnvironment() throws {
    let harness = Harness()
    harness.model.setPreferredShell("/bin/sh")
    harness.model.agentDetection = AgentDetection(found: [
      "claude": URL(fileURLWithPath: "/bin/claude")
    ])
    harness.model.setAgentFlags("--port {{port}}", for: AgentCatalogue.claudeID)
    let session = TerminalSession(
      worktreeID: harness.feature.id,
      workingDirectory: harness.feature.folder,
      title: "Claude Code",
      agentID: AgentCatalogue.claudeID,
    )

    let prepared = harness.model.preparedForLaunch(session)

    #expect(prepared.port == 3010)
    #expect(
      prepared.command?.last?.withoutLeadingPathStatement
        == "claude --port 3010\nexec /bin/sh -l"
    )
    harness.model.select(harness.feature)
    let opened = try #require(harness.engine.opened.last)
    #expect(
      SessionEnvironment.variables(for: opened, socket: URL(fileURLWithPath: "/s"))[
        "MULTISHELL_PORT"
      ] == "3010",
      "reaches the engine's environment",
    )
    #expect(harness.model.workspace.sessions.allSatisfy { $0.port == nil }, "never saved")
  }

  /// A saved tab that comes back as `claude --continue` is the same tab,
  /// and the flags said how that tab is meant to run.
  @Test func aResumedAgentTabIsStartedWithTheFlagsToo() {
    let file = Scratch.statePath("agent-flags")
    defer { Scratch.remove(file.deletingLastPathComponent()) }
    let before = Harness(stateFile: file)
    before.model.setPreferredAgent(AgentCatalogue.claudeID)
    before.model.setAgentFlags("--name={{branch}}", for: AgentCatalogue.claudeID)
    before.model.select(before.main)
    before.store.openTab(
      in: before.main.id,
      title: "Claude Code",
      agentID: AgentCatalogue.claudeID,
    )

    let (after, engine, store, _) = before.relaunched()
    after.select(before.main)

    let opened = engine.opened.first { store.workspace.session($0.id)?.title == "Claude Code" }
    #expect(
      opened?.command?.last?.withoutLeadingPathStatement.hasPrefix(
        "claude --continue '--name=main'\n"
      ) == true
    )
  }

  @Test func aTaskFollowsTheFlagsOnTheFirstLaunchOnly() {
    let harness = Harness()
    harness.model.setPreferredShell("/bin/sh")
    harness.model.agentDetection = AgentDetection(found: [
      "claude": URL(fileURLWithPath: "/bin/claude")
    ])
    harness.model.setAgentFlags("--model opus", for: AgentCatalogue.claudeID)
    let session = TerminalSession(
      worktreeID: harness.feature.id,
      workingDirectory: harness.feature.folder,
      title: "Claude Code",
      agentID: AgentCatalogue.claudeID,
    )
    harness.model.pendingAgentTasks[session.id] = "Fix the redirect"

    #expect(
      harness.model.preparedForLaunch(session).command?.last?.withoutLeadingPathStatement
        == "claude --model opus -- 'Fix the redirect'\nexec /bin/sh -l"
    )
    #expect(
      harness.model.preparedForLaunch(session).command?.last?.withoutLeadingPathStatement
        == "claude --model opus\nexec /bin/sh -l",
      "a relaunch in the same run does not ask again",
    )
  }

  @Test func aCustomCommandReadsItsTaskAndAnEmptyOneWithout() {
    let harness = Harness()
    harness.model.setPreferredShell("/bin/sh")
    harness.model.setCustomAgentCommand("my-agent {{task}}")
    let session = TerminalSession(
      worktreeID: harness.main.id,
      workingDirectory: harness.main.folder,
      title: "Agent",
      agentID: AgentCatalogue.customID,
    )
    harness.model.pendingAgentTasks[session.id] = "Fix the redirect"

    let command = harness.model.preparedForLaunch(session).command
    #expect(command?.prefix(2) == ["/usr/bin/env", "MULTISHELL_TASK=Fix the redirect"])
    #expect(
      harness.model.preparedForLaunch(session).command?.prefix(2)
        == ["/usr/bin/env", "MULTISHELL_TASK="],
      "never left as the literal token for the shell to read",
    )
  }

  @Test func aRenamedWorktreeAndACustomCommandTakePlaceholdersToo() {
    let harness = Harness()
    harness.model.setPreferredShell("/bin/sh")
    harness.model.setPreferredAgent(AgentCatalogue.customID)
    harness.model.setCustomAgentCommand("my-agent --name={{worktree}}")
    harness.model.renameWorktree(harness.feature.id, to: "The fix")
    let session = TerminalSession(
      worktreeID: harness.feature.id,
      workingDirectory: harness.feature.folder,
      title: "Agent",
      agentID: AgentCatalogue.customID,
    )

    let command = harness.model.preparedForLaunch(session).command
    #expect(
      command?.last?.withoutLeadingPathStatement
        == #"my-agent --name="$MULTISHELL_WORKTREE_NAME"\#nexec /bin/sh -l"#
    )
    #expect(
      command?.prefix(2) == ["/usr/bin/env", "MULTISHELL_WORKTREE_NAME=The fix"],
      "the value is handed over around the shell, never written into its line",
    )
  }

  @Test func theCustomShellPathReachesTabsUnlessTheProjectOverridesIt() {
    let harness = Harness()
    let session = TerminalSession(
      worktreeID: harness.main.id,
      workingDirectory: harness.main.folder,
      title: "Shell",
    )
    harness.model.setPreferredShell(ShellChoice.customID)
    #expect(
      harness.model.preparedForLaunch(session).shellOverride == ShellChoice.loginShellPath(),
      "blank path",
    )

    harness.model.setCustomShellPath("/no/such/shell")
    #expect(harness.model.preparedForLaunch(session).shellOverride == "/no/such/shell")

    harness.model.setCustomShellPath(" /bin/sh ")
    #expect(harness.model.preparedForLaunch(session).shellOverride == "/bin/sh")
    harness.model.setSettings(ProjectSettings(preferredShellID: "/bin/bash"), for: harness.project)
    #expect(
      harness.model.preparedForLaunch(session).shellOverride == "/bin/bash",
      "a project override still wins",
    )
  }

  @Test func aSavedAgentTabResumesWhereItCanAndIsAShellWhereItCannot() {
    let file = Scratch.statePath("agent-relaunch")
    defer { Scratch.remove(file.deletingLastPathComponent()) }
    let before = Harness(stateFile: file)
    before.model.select(before.main)
    before.store.openTab(in: before.main.id, title: "Claude Code", agentID: "claude")
    before.store.openTab(in: before.main.id, title: "Flagless", agentID: "flagless")

    let (after, engine, store, _) = before.relaunched()
    after.select(before.main)

    let byTitle = Dictionary(
      uniqueKeysWithValues: engine.opened.map { (store.workspace.session($0.id)!.title, $0) }
    )
    #expect(
      byTitle["Claude Code"]?.command?.last?.withoutLeadingPathStatement.hasPrefix(
        "claude --continue\n"
      ) == true
    )
    #expect(
      byTitle["Flagless"]?.command == nil,
      "no resume flag, so a plain shell keeps the title",
    )
    #expect(after.title(of: store.workspace.tabs(in: before.main.id)[2]) == "Flagless")
  }

  /// Each agent's own resume flag picks the latest conversation in the directory,
  /// so two tabs of one agent in a worktree both came back as the later one.
  @Test func twoAgentTabsInOneWorktreeEachResumeTheirOwnConversation() {
    let file = Scratch.statePath("agent-conversations")
    defer { Scratch.remove(file.deletingLastPathComponent()) }
    let before = Harness(stateFile: file)
    before.model.select(before.main)
    let first = before.store.openTab(in: before.main.id, title: "A", agentID: "claude")!
    let second = before.store.openTab(in: before.main.id, title: "B", agentID: "claude")!
    before.model.reconcileSessions(takingFocus: false)
    for (tab, conversation) in [(first, "conv-a"), (second, "conv-b")] {
      before.messageSource.send(
        SessionStateReport(
          state: .running,
          sessionID: tab.focusedSessionID,
          agentID: "claude",
          resumableConversationID: conversation,
        )
      )
    }

    let (after, engine, store, _) = before.relaunched()
    after.select(before.main)

    let byTitle = Dictionary(
      uniqueKeysWithValues: engine.opened.map { (store.workspace.session($0.id)!.title, $0) }
    )
    #expect(
      byTitle["A"]?.command?.last?.withoutLeadingPathStatement.hasPrefix("claude --resume conv-a\n")
        == true,
      "\(byTitle["A"]?.command ?? [])",
    )
    #expect(
      byTitle["B"]?.command?.last?.withoutLeadingPathStatement.hasPrefix("claude --resume conv-b\n")
        == true
    )
  }

  @Test func anAgentTabWithNoConversationBesideAnotherOfItsAgentStartsFreshNotTheLatest() {
    let file = Scratch.statePath("agent-conversation-missing")
    defer { Scratch.remove(file.deletingLastPathComponent()) }
    let before = Harness(stateFile: file)
    before.model.select(before.main)
    let first = before.store.openTab(in: before.main.id, title: "A", agentID: "claude")!
    before.store.openTab(in: before.main.id, title: "B", agentID: "claude")
    before.model.reconcileSessions(takingFocus: false)
    before.messageSource.send(
      SessionStateReport(
        state: .running,
        sessionID: first.focusedSessionID,
        agentID: "claude",
        resumableConversationID: "conv-a",
      )
    )

    let (after, engine, store, _) = before.relaunched()
    after.select(before.main)

    let byTitle = Dictionary(
      uniqueKeysWithValues: engine.opened.map { (store.workspace.session($0.id)!.title, $0) }
    )
    #expect(
      byTitle["A"]?.command?.last?.withoutLeadingPathStatement.hasPrefix("claude --resume conv-a\n")
        == true
    )
    #expect(
      byTitle["B"]?.command?.last?.withoutLeadingPathStatement.hasPrefix("claude\n") == true,
      "\(byTitle["B"]?.command ?? [])",
    )
  }

  @Test func anotherAgentRunAtATabsPromptLeavesTheTabsConversationAlone() throws {
    let harness = Harness()
    harness.model.select(harness.main)
    let tab = try #require(harness.store.openTab(in: harness.main.id, agentID: "claude"))
    harness.model.reconcileSessions(takingFocus: false)
    let id = tab.focusedSessionID

    for (agent, conversation) in [("claude", "mine"), ("codex", "theirs")] {
      harness.messageSource.send(
        SessionStateReport(
          state: .running,
          sessionID: id,
          agentID: agent,
          resumableConversationID: conversation,
        )
      )
    }

    #expect(harness.model.workspace.session(id)?.agentConversationID == "mine")
  }

  /// Copilot runs a subagent as a conversation of its own, whose prompt and
  /// tool events name the child's id and no transcript to tell it by.
  @Test func aCopilotSubagentLeavesTheTabOnItsOwnConversation() throws {
    let harness = Harness()
    harness.model.select(harness.main)
    let tab = try #require(harness.store.openTab(in: harness.main.id, agentID: "copilot"))
    harness.model.reconcileSessions(takingFocus: false)
    let id = tab.focusedSessionID

    for json in [
      CopilotPayload.sessionStart, CopilotPayload.prompt, CopilotPayload.taskCall,
      CopilotPayload.childPrompt, CopilotPayload.childTool,
    ] {
      let payload = try #require(AgentHookPayload(json: Data(json.utf8)))
      if let report = AgentHookCatalogue.copilot.report(
        for: payload,
        sessionID: id,
        workingDirectory: nil,
        pid: nil,
      ) {
        harness.messageSource.send(report)
      }
    }

    #expect(harness.model.workspace.session(id)?.agentConversationID == CopilotPayload.parent)
  }

  @Test func anAgentThatIsNotInstalledOpensAShellAndSaysSoOnce() {
    let harness = Harness()
    harness.model.loginEnvironment = LoginShellEnvironment(
      variables: ["PATH": "/usr/bin"],
      source: .loginShell(URL(fileURLWithPath: "/bin/zsh")),
    )
    harness.model.agentDetection = AgentDetection(searchPath: "/usr/bin")
    harness.model.setPreferredAgent("claude")
    harness.model.select(harness.main)
    harness.model.presentedError = nil

    harness.model.newAgentTab()
    #expect(harness.engine.opened.last?.command == nil)
    #expect(harness.model.presentedError?.title == "Claude Code is not installed")

    harness.model.presentedError = nil
    harness.model.newAgentTab()
    #expect(harness.model.presentedError == nil, "reported once per run")
    #expect(harness.model.workspace.tabs(in: harness.main.id).count == 3)
  }

  @Test func theCustomEntryRunsWhatWasTyped() {
    let harness = Harness()
    harness.model.setPreferredAgent("custom")
    harness.model.setCustomAgentCommand("my-agent --fast")
    harness.model.select(harness.main)
    harness.model.newAgentTab()
    #expect(
      harness.engine.opened.last?.command?.last?.withoutLeadingPathStatement.hasPrefix(
        "my-agent --fast\n"
      ) == true
    )
    #expect(
      harness.model.title(of: harness.model.workspace.activeTab(in: harness.main.id)!)
        == "Custom command"
    )
  }
}
