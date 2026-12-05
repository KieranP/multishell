import Foundation

/// The agents whose hooks Multishell knows how to write, and the one line they
/// all run. See Docs/design/agents/reports-and-hooks.md for why each event was chosen.
public enum AgentHookCatalogue {
  public static let subcommand = "agent-hook"
  /// What the first builds wrote. The helper exits 0 on it and reports nothing,
  /// as an exit of 2 is Claude blocking the tool; the line is ours to replace.
  public static let retiredSubcommand = "claude-hook"
  /// An agent kills a hook that runs longer than this. The helper connects,
  /// writes one line and exits; anything longer means the app is wedged.
  static let timeoutSeconds = 5
  /// Codex clamps its exit events' hooks to three seconds and warns at every
  /// start where one asks for more.
  private static let codexExitTimeoutSeconds = 3

  /// `$HOME` first, as the agents themselves read it: the account's home
  /// ignores it, and a test's helper then wrote the developer's own files.
  static let home: URL =
    ProcessInfo.processInfo.environment["HOME"]?.nonEmpty
    .map { URL(fileURLWithPath: $0, isDirectory: true) }
    ?? FileManager.default.homeDirectoryForCurrentUser

  public static let integrations: [AgentHookIntegration] = [
    claude, codex, gemini, antigravity, copilot, openCode,
  ]

  /// The notification types of Claude's that announce rather than ask, a plugin's
  /// `ui.notify` among them. A deny list; see agents/reports-and-hooks.md.
  private static let claudeAnnouncements: Set<String> = [
    "idle_prompt", "agent_completed", "auth_success", "quota_auto_resume_fired",
    "computer_use_enter", "computer_use_exit", "elicitation_complete", "elicitation_response",
    "push_notification", "plugin_notification", "model_refusal_fallback",
  ]

  /// Claude Code: `$CLAUDE_CONFIG_DIR` or `~/.claude`, asked for a permission or MCP request and a notification.
  /// Subagents go on a roster: `Stop` ends only the main loop, so Done waits for the last one out.
  static let claude = AgentHookIntegration(
    id: AgentCatalogue.claudeID,
    file: underHome(".claude/settings.json"),
    events: [
      AgentHookEvent("SessionStart", .idle, startsSession: true),
      AgentHookEvent("UserPromptSubmit", .running, isPrompt: true),
      AgentHookEvent("PreToolUse", .running),
      AgentHookEvent("PostToolUse", .running),
      AgentHookEvent("PostToolUseFailure", .running),
      AgentHookEvent(
        "PermissionRequest",
        .attention,
        meansWaitingOnlyWhenPrompting: true,
        isSilent: true,
      ),
      AgentHookEvent("Elicitation", .attention, isSilent: true),
      AgentHookEvent("ElicitationResult", .running),
      AgentHookEvent(
        "Notification",
        .attention,
        ignoredNotificationTypes: claudeAnnouncements,
        announcesRaisedPrompt: true,
      ),
      AgentHookEvent("SubagentStart", .running, subagentPhase: .started),
      AgentHookEvent("SubagentStop", .running, subagentPhase: .ended),
      AgentHookEvent("Stop", .done),
      AgentHookEvent("StopFailure", .failed),
      AgentHookEvent("Interrupt", .idle, backgroundWorkSurvival: .always),
      AgentHookEvent("SessionEnd", .idle, backgroundWorkSurvival: .whenReason("clear")),
    ],
    format: .userSettingsFile(timeoutIsInMilliseconds: false),
    resumption: .always,
    wakingTaskTypes: claudeWakingTaskTypes,
    transcriptQueuesNotices: true,
    transcriptShowsPendingQuestion: true,
    keepsWorkerMetadataBesideTranscript: true,
    toolResultsNameBackgroundTasks: true,
    relocation: .folder(variable: "CLAUDE_CONFIG_DIR"),
  )

  /// Claude's own labels for work whose end is announced to the model, read
  /// from its binary; the rest never end or end unannounced. See agents/background-work.md.
  private static let claudeWakingTaskTypes: Set<String> = [
    "subagent", "shell", "workflow", "MCP task", "cloud session",
  ]

  /// Codex: `~/.codex/hooks.json`, the JSON half of a file whose `config.toml` half is not ours to
  /// rewrite. It spells its subagent events and their fields as Claude does.
  static let codex = AgentHookIntegration(
    id: AgentCatalogue.codexID,
    file: underHome(".codex/hooks.json"),
    events: [
      AgentHookEvent("SessionStart", .idle, startsSession: true),
      AgentHookEvent("UserPromptSubmit", .running, isPrompt: true),
      AgentHookEvent("PreToolUse", .running),
      AgentHookEvent("PostToolUse", .running),
      AgentHookEvent("PermissionRequest", .attention, meansWaitingOnlyWhenPrompting: true),
      AgentHookEvent("SubagentStart", .running, subagentPhase: .started),
      AgentHookEvent("SubagentStop", .running, subagentPhase: .ended),
      AgentHookEvent("Stop", .done),
      AgentHookEvent("Interrupt", .idle, timeoutSeconds: codexExitTimeoutSeconds),
      AgentHookEvent("SessionEnd", .idle, timeoutSeconds: codexExitTimeoutSeconds),
    ],
    format: .userSettingsFile(timeoutIsInMilliseconds: false),
    trustNote:
      t("agent-hooks.codex-trust"),
  )

  /// Gemini CLI: `.gemini/settings.json` under `$GEMINI_CLI_HOME` or `~`, its events
  /// named for what they come before and after, its timeout in milliseconds.
  static let gemini = AgentHookIntegration(
    id: AgentCatalogue.geminiID,
    file: underHome(".gemini/settings.json"),
    events: [
      AgentHookEvent("SessionStart", .idle, startsSession: true),
      AgentHookEvent("BeforeAgent", .running, isPrompt: true),
      AgentHookEvent("BeforeTool", .running),
      AgentHookEvent("AfterTool", .running),
      AgentHookEvent("Notification", .attention),
      AgentHookEvent("AfterAgent", .done),
      AgentHookEvent("SessionEnd", .idle),
    ],
    format: .userSettingsFile(timeoutIsInMilliseconds: true),
    backgroundShellMarker: geminiShellMarker,
    resumption: .whenGeminiSettingsSay,
    relocation: .home(variable: "GEMINI_CLI_HOME"),
  )

  /// In the wrapper every shell-tool command runs in and nothing else does, so
  /// no MCP server matches. Not a documented contract; see agents/background-work.md.
  private static let geminiShellMarker = "/gemini-shell-"

  /// Antigravity CLI reads `~/.gemini/config/hooks.json`, sets of hooks by name.
  /// Four of its six events, none asking for the user, Stop once per state.
  static let antigravity = AgentHookIntegration(
    id: AgentCatalogue.antigravityID,
    file: underHome(".gemini/config/hooks.json"),
    events: [
      AgentHookEvent("SessionStart", .idle, startsSession: true),
      AgentHookEvent("PreInvocation", .running, isPrompt: true),
      AgentHookEvent("PreToolUse", .running, matcher: "*"),
      AgentHookEvent(AgentHookPayload.antigravityStop, .done),
      AgentHookEvent(
        AgentHookPayload.antigravityStop,
        .idle,
        reportedName: AgentHookPayload.antigravityCancelledStop,
      ),
      AgentHookEvent(
        AgentHookPayload.antigravityStop,
        .failed,
        reportedName: AgentHookPayload.antigravityFailedStop,
      ),
    ],
    format: .namedHookSet("multishell"),
    payloadSpelling: .antigravity,
  )

  /// Copilot CLI reads every JSON file in `~/.copilot/hooks`. Ours uses its VS Code spelling, whose
  /// SubagentStart names no id, so a worker goes on at its first event; see agents/subagents.md.
  static let copilot = AgentHookIntegration(
    id: AgentCatalogue.copilotID,
    file: underHome(".copilot/hooks/multishell.json"),
    events: [
      AgentHookEvent("SessionStart", .idle, startsSession: true),
      AgentHookEvent("UserPromptSubmit", .running, isPrompt: true),
      AgentHookEvent("PreToolUse", .running),
      AgentHookEvent("PostToolUse", .running),
      AgentHookEvent("PostToolUseFailure", .running),
      AgentHookEvent(
        "notification",
        .attention,
        reportedName: "Notification",
        matcher: "permission_prompt|elicitation_dialog",
      ),
      AgentHookEvent("SubagentStop", .running, subagentPhase: .ended),
      AgentHookEvent("Stop", .done),
      AgentHookEvent("SessionEnd", .idle),
    ],
    format: .ownHookFile,
    resumption: .always,
    subagentsAreConversations: true,
  )

  /// OpenCode has no hooks in its settings: what a session is doing shows only
  /// to a plugin, so it is given one.
  static let openCode = AgentHookIntegration(
    id: AgentCatalogue.openCodeID,
    file: underHome(".config/opencode/plugin/multishell.js"),
    events: [],
    format: .plugin,
  )

  public static func integration(_ id: String) -> AgentHookIntegration? {
    integrations.first { $0.id == id }
  }

  private static func underHome(_ path: String) -> URL {
    home.appendingPathComponent(path)
  }
}
