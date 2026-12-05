import Foundation
import TestScratch
import Testing

@testable import MultishellCore

extension AgentHookIntegrationReportsTests {
  private func state(
    _ integration: AgentHookIntegration,
    _ event: String,
    mode: String? = nil,
  ) -> SessionState? {
    integration.event(for: AgentHookPayload(eventName: event, permissionMode: mode))?.state
  }

  /// Asked for so the roster can be kept: `Stop` is the main loop stopping,
  /// which happens while these are still going. What they move is the roster.
  @Test func claudesSubagentStartAndStopAreItsOnlyWorkerEvents() {
    let claude = AgentHookCatalogue.claude
    #expect(claude.events.first { $0.name == "SubagentStart" }?.subagentPhase == .started)
    #expect(claude.events.first { $0.name == "SubagentStop" }?.subagentPhase == .ended)
    #expect(
      claude.events.filter { $0.subagentPhase != nil }.count == 2,
      "one event each way, or a worker never leaves the roster",
    )
  }

  @Test func claudesInterruptAndClearReportAnIdleThatKeepsBackgroundWork() {
    let claude = AgentHookCatalogue.claude
    func report(_ event: String, reason: String?) -> SessionStateReport? {
      claude.report(
        for: AgentHookPayload(eventName: event, reason: reason),
        sessionID: nil,
        workingDirectory: nil,
        pid: nil,
      )
    }
    let interrupt = report("Interrupt", reason: "stop")
    #expect(interrupt?.state == .idle)
    #expect(interrupt?.keepsBackgroundWork == true)
    let cleared = report("SessionEnd", reason: "clear")
    #expect(cleared?.state == .idle)
    #expect(cleared?.keepsBackgroundWork == true)
    let quit = report("SessionEnd", reason: "prompt_input_exit")
    #expect(quit?.state == .idle)
    #expect(quit?.keepsBackgroundWork == nil, "quitting ends the background work with Claude")
  }

  /// Ctrl+C fires no hook and the workers it killed send no stop, so the
  /// next prompt is what empties the roster.
  @Test func eachAgentMarksTheOneEventThatIsANewPrompt() {
    let claude = AgentHookCatalogue.claude
    #expect(claude.events.first { $0.name == "UserPromptSubmit" }?.isPrompt == true)
    #expect(claude.events.filter(\.isPrompt).count == 1)
    #expect(
      AgentHookCatalogue.codex.events.first { $0.name == "UserPromptSubmit" }?.isPrompt == true
    )
    #expect(
      AgentHookCatalogue.copilot.events.first { $0.name == "UserPromptSubmit" }?.isPrompt == true
    )
    #expect(
      AgentHookCatalogue.gemini.events.first { $0.name == "BeforeAgent" }?.isPrompt == true
    )
  }

  @Test func eachAgentsEventsMapToTheStatesTheyStandFor() {
    let claude = AgentHookCatalogue.claude
    #expect(state(claude, "UserPromptSubmit") == .running)
    #expect(state(claude, "PreToolUse") == .running)
    #expect(state(claude, "PostToolUse") == .running)
    #expect(state(claude, "PermissionRequest") == .attention)
    #expect(state(claude, "PermissionDenied") == nil, "only an auto-mode classifier's refusal")
    #expect(state(claude, "Notification") == .attention)
    #expect(state(claude, "Stop") == .done)
    #expect(state(claude, "StopFailure") == .failed)
    #expect(state(claude, "SessionEnd") == .idle)
    #expect(state(claude, "SessionStart") == .idle)
    #expect(state(claude, "SubagentStart") == .running)
    #expect(state(claude, "SubagentStop") == .running, "the agent is still working")
    #expect(
      state(claude, "PostToolUseFailure") == .running,
      "a tool failing is not a turn failing",
    )
    #expect(state(claude, "Elicitation") == .attention)
    #expect(state(claude, "Elicitation", mode: "auto") == .attention, "no classifier answers it")
    #expect(state(claude, "ElicitationResult") == .running)
    #expect(state(claude, "PreCompact") == nil)
    #expect(state(claude, "PostCompact") == nil, "it fires when the compaction is over")
    #expect(state(claude, "SomethingNew") == nil)

    let codex = AgentHookCatalogue.codex
    #expect(state(codex, "PermissionRequest") == .attention, "Codex's own Notification")
    #expect(state(codex, "Stop") == .done)
    #expect(state(codex, "Interrupt") == .idle, "the turn ended, nothing finished")
    #expect(state(codex, "Notification") == nil, "an event Codex does not have")
    #expect(state(codex, "PostToolUseFailure") == nil, "its PostToolUse fires on a failure too")

    let copilot = AgentHookCatalogue.copilot
    #expect(state(copilot, "PostToolUse") == .running)
    #expect(state(copilot, "PostToolUseFailure") == .running, "PostToolUse is success only")

    let gemini = AgentHookCatalogue.gemini
    #expect(state(gemini, "BeforeAgent") == .running)
    #expect(state(gemini, "BeforeTool") == .running)
    #expect(state(gemini, "AfterAgent") == .done)
    #expect(state(gemini, "Notification") == .attention)
    #expect(state(gemini, "Stop") == nil, "Gemini names its own events")
  }

  /// Codex asks its hook before deciding a call needs anyone, so under a mode that never
  /// stops a request is work, and a banner would land on every full-auto tool call.
  @Test func codexOnlyWaitsInAModeThatStopsForTheUser() {
    let codex = AgentHookCatalogue.codex
    #expect(state(codex, "PermissionRequest", mode: "default") == .attention)
    #expect(state(codex, "PermissionRequest", mode: "acceptEdits") == .attention)
    #expect(state(codex, "PermissionRequest", mode: "dontAsk") == nil)
    #expect(state(codex, "PermissionRequest", mode: "bypassPermissions") == nil)
    #expect(
      state(codex, "PermissionRequest", mode: nil) == .attention,
      "said nothing: assume it asks",
    )
    #expect(
      state(codex, "PermissionRequest", mode: "a-mode-from-a-later-codex") == .attention,
      "a blue dot too early beats one that never comes",
    )
    #expect(state(codex, "Stop", mode: "dontAsk") == .done, "the mode governs that event only")
  }

  @Test func claudeOnlyWaitsOnARequestInAModeThatStopsForTheUser() {
    let claude = AgentHookCatalogue.claude
    #expect(state(claude, "PermissionRequest", mode: "default") == .attention)
    #expect(state(claude, "PermissionRequest", mode: "plan") == .attention)
    #expect(state(claude, "PermissionRequest", mode: "bypassPermissions") == nil)
    #expect(state(claude, "PermissionRequest", mode: "dontAsk") == nil)
    #expect(
      state(claude, "Notification", mode: "auto") == .attention,
      "the mode governs that event only",
    )
  }

  /// Claude 2.1.332 runs the hook only once auto mode's classifier has decided to ask, and
  /// names the mode `auto` all the same.
  @Test func claudesRequestInAutoModeMovesTheDotSilently() {
    let report = AgentHookCatalogue.claude.report(
      for: AgentHookPayload(eventName: "PermissionRequest", permissionMode: "auto"),
      sessionID: nil,
      workingDirectory: nil,
      pid: nil,
    )
    #expect(report?.state == .attention)
    #expect(report?.isSilent == true)
  }

  @Test func claudesNotificationSaysItMayOnlyAnnounceAPromptItsRequestRaised() {
    let claude = AgentHookCatalogue.claude
    func announces(_ event: String) -> Bool? {
      claude.report(
        for: AgentHookPayload(eventName: event, notificationType: "permission_prompt"),
        sessionID: nil,
        workingDirectory: nil,
        pid: nil,
      )?
      .announcesRaisedPrompt
    }
    #expect(announces("Notification") == true)
    #expect(announces("PermissionRequest") == nil)
  }

  /// Claude reports a standing prompt twice, immediately and again six
  /// seconds later. Both move the dot; only the second is worth a banner.
  @Test func claudeAsksTwiceForOnePromptAndOnlyOneOfThemIsHeard() throws {
    let claude = AgentHookCatalogue.claude
    let request = try #require(claude.event(for: AgentHookPayload(eventName: "PermissionRequest")))
    let notification = try #require(claude.event(for: AgentHookPayload(eventName: "Notification")))
    #expect(request.state == notification.state)
    #expect(request.isSilent)
    #expect(!notification.isSilent)
    #expect(
      claude.events.filter(\.isSilent).map { $0.name } == ["PermissionRequest", "Elicitation"]
    )
    #expect(
      AgentHookCatalogue.integrations.allSatisfy { integration in
        integration.events.filter(\.isSilent).allSatisfy { $0.state == .attention }
      },
      "only the immediate half of a prompt goes unheard",
    )
  }

  @Test func codexsRequestIsItsOnlyWordOfAPromptSoItRaisesTheBanner() throws {
    let codex = AgentHookCatalogue.codex
    let request = try #require(
      codex.event(for: AgentHookPayload(eventName: "PermissionRequest", permissionMode: "default"))
    )
    #expect(!request.isSilent)
    for integration in AgentHookCatalogue.integrations
    where integration.events.contains(where: \.isSilent) {
      #expect(
        integration.events.contains { !$0.isSilent && $0.state == .attention },
        "\(integration.id) silences a prompt nothing else announces",
      )
    }
  }

  /// An MCP server's question comes as Elicitation at once and as a Notification
  /// six seconds later, and ElicitationResult is the answer a permission never sends.
  @Test func claudeAsksTwiceForAnMCPServersQuestionAndHearsTheAnswer() throws {
    let claude = AgentHookCatalogue.claude
    let elicitation = try #require(claude.event(for: AgentHookPayload(eventName: "Elicitation")))
    let notification = try #require(
      claude.event(
        for: AgentHookPayload(eventName: "Notification", notificationType: "elicitation_dialog")
      )
    )
    #expect(elicitation.isSilent)
    #expect(!notification.isSilent)
    #expect(elicitation.state == notification.state)
    #expect(claude.event(for: AgentHookPayload(eventName: "ElicitationResult"))?.state == .running)
  }

  /// Claude notifies for a finished login or a resumed quota as for a question, and the
  /// idle one a minute after a turn follows the Done its Stop already reported.
  @Test func claudeOnlyWaitsOnANotificationThatAsksSomething() {
    let claude = AgentHookCatalogue.claude
    func state(_ type: String?) -> SessionState? {
      claude.event(for: AgentHookPayload(eventName: "Notification", notificationType: type))?.state
    }
    #expect(state("permission_prompt") == .attention)
    #expect(state("worker_permission_prompt") == .attention)
    #expect(state("elicitation_dialog") == .attention)
    #expect(state("agent_needs_input") == .attention)
    #expect(state("idle_prompt") == nil, "the Stop of that turn already said Done")
    #expect(state("agent_completed") == nil)
    #expect(state("auth_success") == nil)
    #expect(state("quota_auto_resume_fired") == nil)
    for announcement in [
      "computer_use_enter", "computer_use_exit", "elicitation_complete", "elicitation_response",
      "push_notification", "plugin_notification", "model_refusal_fallback",
    ] {
      #expect(state(announcement) == nil, "\(announcement)")
    }
    #expect(state("quota_auto_resume_stale") == .attention, "it asks for Return")
    #expect(state("quota_auto_resume_disabled") == .attention, "it asks for a prompt")
    #expect(state(nil) == .attention, "a Claude from before the field keeps its banner")
    #expect(
      state("plan_approval_prompt") == .attention,
      "a type this build has not heard of is taken to ask; Docs/design/agents/reports-and-hooks.md",
    )
    #expect(
      claude.event(for: AgentHookPayload(eventName: "Stop", notificationType: "idle_prompt"))?
        .state == .done,
      "the types govern that event only",
    )
    #expect(
      claude.events.allSatisfy { $0.state == .attention || $0.ignoredNotificationTypes.isEmpty },
      "no event but a question is filtered by type",
    )
    #expect(
      AgentHookCatalogue.integrations.filter { $0.id != AgentCatalogue.claudeID }
        .allSatisfy { $0.events.allSatisfy(\.ignoredNotificationTypes.isEmpty) },
      "Claude is the only agent whose payload names a type",
    )
  }

  /// Copilot takes `notification` in its file and reports `Notification`;
  /// a hook that read one name for the other would map nothing.
  @Test func copilotIsAskedByOneNameAndReportsByAnother() throws {
    let copilot = AgentHookCatalogue.copilot
    let event = try #require(copilot.events.first { $0.state == .attention })
    #expect(event.name == "notification")
    #expect(event.reportedName == "Notification")
    #expect(state(copilot, "Notification") == .attention)
    #expect(state(copilot, "notification") == nil, "what the payload says decides")
    #expect(state(copilot, "Stop") == .done)
  }

  /// Copilot notifies for a finished background shell as for a question, so the file asks
  /// for the question types by matcher rather than this code sorting them.
  @Test func copilotAsksOnlyForTheNotificationsThatAreQuestions() throws {
    let event = try #require(AgentHookCatalogue.copilot.events.first { $0.state == .attention })
    #expect(event.matcher == "permission_prompt|elicitation_dialog")
    #expect(
      AgentHookCatalogue.copilot.events.allSatisfy { $0.state == .attention || $0.matcher == nil },
      "nothing else needs filtering",
    )
    #expect(
      AgentHookCatalogue.gemini.events.allSatisfy { $0.matcher == nil },
      "Gemini raises a Notification for a tool permission and nothing else",
    )
  }

  @Test func codexNamesASubagentAsClaudeDoes() throws {
    let codex = AgentHookCatalogue.codex
    #expect(codex.events.first { $0.name == "SubagentStart" }?.subagentPhase == .started)
    #expect(codex.events.first { $0.name == "SubagentStop" }?.subagentPhase == .ended)
    let inCodex = try #require(
      AgentHookPayload(
        json: Data(
          #"{"hook_event_name":"PreToolUse","agent_id":"t2","agent_type":"worker","tool_name":"shell"}"#
            .utf8
        )
      )
    )
    #expect(
      codex.event(for: inCodex)?.workerChange(for: inCodex)
        == WorkerReport(id: "t2", phase: .working, type: "worker")
    )
    #expect(
      AgentHookCatalogue.gemini.events.allSatisfy { $0.subagentPhase == nil },
      "Gemini says nothing about a subagent to a hook",
    )
  }

  /// Captured from Copilot 1.0.87: a subagent is a conversation of its own,
  /// its Stop filed under its parent's transcript, and its end names it.
  @Test func copilotNamesASubagentByItsConversation() throws {
    let copilot = AgentHookCatalogue.copilot
    let parent = CopilotPayload.parent
    let child = CopilotPayload.child
    func payload(_ json: String) throws -> AgentHookPayload {
      try #require(AgentHookPayload(json: Data(json.utf8)))
    }

    let childStop = try payload(CopilotPayload.childStop)
    #expect(copilot.event(for: childStop) == nil)
    let ownStop = try payload(CopilotPayload.stop)
    #expect(copilot.event(for: ownStop)?.state == .done)
    let fileNamedForItself = try payload(
      #"{"hook_event_name":"Stop","session_id":"\#(parent)","transcript_path":"/Users/dev/.copilot/session-state/\#(parent).jsonl"}"#
    )
    #expect(
      copilot.event(for: fileNamedForItself)?.state == .done,
      "a transcript naming the conversation anywhere is its own",
    )
    #expect(
      AgentHookCatalogue.claude.event(for: childStop)?.state == .done,
      "only an agent that runs workers as conversations is read this way",
    )

    let childTool = try payload(CopilotPayload.childTool)
    #expect(
      copilot.report(for: childTool, sessionID: nil, workingDirectory: nil, pid: nil)?
        .conversationID == child
    )
    #expect(
      AgentHookCatalogue.claude.report(
        for: childTool,
        sessionID: nil,
        workingDirectory: nil,
        pid: nil,
      )?
      .conversationID
        == nil
    )

    let end = try payload(CopilotPayload.subagentStop)
    #expect(
      copilot.event(for: end)?.workerChange(for: end)
        == WorkerReport(id: child, phase: .ended, type: "general-purpose")
    )
    #expect(
      !copilot.events.contains { $0.name == "SubagentStart" },
      "its start names no id, and arrives in a spelling no event is read in",
    )
  }
}
