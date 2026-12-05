import Foundation

/// How one agent is asked to say what it is doing, and where that is
/// written; see Docs/design/agents/reports-and-hooks.md.
public struct AgentHookIntegration: Identifiable, Sendable {
  /// How a file spells the hooks, and whether it is the user's or ours.
  enum Format: Sendable {
    /// `hooks` in a file the user keeps their own settings in, ours merged
    /// in and back out. Gemini counts the timeout in milliseconds.
    case userSettingsFile(timeoutIsInMilliseconds: Bool)
    /// Copilot reads every JSON file in its hooks directory, so ours is a
    /// file of its own: written whole, deleted to remove it.
    case ownHookFile
    /// A JavaScript plugin, OpenCode having no hooks in its settings at
    /// all. A file of ours alone, like the one above.
    case plugin
    /// Antigravity keeps named sets of hooks in a file of the user's; ours is
    /// the set of this name, its events directly under it.
    case namedHookSet(String)

    /// Whether the file holds nothing but what Multishell wrote.
    var isOursAlone: Bool {
      switch self {
      case .userSettingsFile, .namedHookSet: false
      case .ownHookFile, .plugin: true
      }
    }
  }

  /// How the payload on stdin is spelled. Antigravity's names no event, so
  /// its hook line does.
  enum PayloadSpelling: Sendable {
    case hookEventName
    case antigravity

    var hookLineNamesEvent: Bool {
      switch self {
      case .hookEventName: false
      case .antigravity: true
      }
    }
  }

  /// The variable an agent reads its file's place from, and what it names.
  enum Relocation: Sendable {
    /// Claude's `CLAUDE_CONFIG_DIR`: the folder holding the file.
    case folder(variable: String)
    /// Gemini's `GEMINI_CLI_HOME`: a home the file sits under as it does under `~`.
    case home(variable: String)

    var variable: String {
      switch self {
      case .folder(let variable), .home(let variable): variable
      }
    }
  }

  enum Resumption: Sendable {
    case never
    case always
    /// Only where the user's settings turn it on, read at each Done.
    case whenGeminiSettingsSay
  }

  /// The agent's catalogue id, which the hook line carries so a report says
  /// who is at the pane's prompt.
  public let id: String
  /// Where the hooks go when the environment moves nothing: see `file(in:)`.
  let file: URL
  let relocation: Relocation?
  let events: [AgentHookEvent]
  /// One event per name, the first listed: Antigravity's Stop stands for three
  /// states and is written once.
  let writtenEvents: [AgentHookEvent]
  let format: Format
  let payloadSpelling: PayloadSpelling
  /// What the agent asks of the user before it will run a hook, when it
  /// asks anything at all. Codex trusts a hook only once told to.
  public let trustNote: String?
  /// What the command line of a shell the agent runs a tool in holds, so its
  /// Stop can name those still running; see Docs/design/agents/background-work.md.
  let backgroundShellMarker: String?
  /// Whether the agent takes another turn when the work it left out at its
  /// Stop ends, which then pays the Done; see Docs/design/agents/background-work.md.
  let resumption: Resumption
  /// Whether a subagent is a conversation of its own, firing its own prompt
  /// and Stop, which only its conversation id tells apart; see agents/subagents.md.
  let subagentsAreConversations: Bool
  /// The kinds of listed work whose end reaches the model and wakes it. One
  /// counted that never wakes it holds the pane Working for good; see agents/background-work.md.
  let wakingTaskTypes: Set<String>
  /// Whether the agent's transcript shows a finished task's notice still
  /// queued at a Stop, which starts a turn straight after; see agents/background-work.md.
  let transcriptQueuesNotices: Bool
  /// Whether the agent's questions reach a hook as permission prompts, which
  /// only its transcript tells apart; see agents/reports-and-hooks.md.
  let transcriptShowsPendingQuestion: Bool
  /// Whether the agent keeps a file per worker beside its transcript naming
  /// the worker's parent; see agents/background-work.md.
  let keepsWorkerMetadataBesideTranscript: Bool
  /// Whether a tool call's result names the background task it launched or
  /// stopped; see agents/background-work.md.
  let toolResultsNameBackgroundTasks: Bool

  public var name: String { AgentCatalogue.agent(id)?.name ?? id }

  public var isOursAlone: Bool { format.isOursAlone }

  private var namedHookSetName: String? {
    if case .namedHookSet(let name) = format { return name }
    return nil
  }

  var isNamedHookSet: Bool { namedHookSetName != nil }

  var sectionKey: String { namedHookSetName ?? "hooks" }

  /// Whether its hooks or plugin can say it is waiting for the user, which
  /// Antigravity's cannot.
  public var reportsWaiting: Bool {
    isPlugin || events.contains { $0.state == .attention }
  }

  public var isPlugin: Bool {
    if case .plugin = format { return true }
    return false
  }

  init(
    id: String,
    file: URL,
    events: [AgentHookEvent],
    format: Format,
    payloadSpelling: PayloadSpelling = .hookEventName,
    trustNote: String? = nil,
    backgroundShellMarker: String? = nil,
    resumption: Resumption = .never,
    subagentsAreConversations: Bool = false,
    wakingTaskTypes: Set<String> = [],
    transcriptQueuesNotices: Bool = false,
    transcriptShowsPendingQuestion: Bool = false,
    keepsWorkerMetadataBesideTranscript: Bool = false,
    toolResultsNameBackgroundTasks: Bool = false,
    relocation: Relocation? = nil,
  ) {
    self.id = id
    self.file = file
    self.relocation = relocation
    self.events = events
    writtenEvents = events.uniqued(by: \.name)
    self.format = format
    self.payloadSpelling = payloadSpelling
    self.trustNote = trustNote
    self.backgroundShellMarker = backgroundShellMarker
    self.resumption = resumption
    self.subagentsAreConversations = subagentsAreConversations
    self.wakingTaskTypes = wakingTaskTypes
    self.transcriptQueuesNotices = transcriptQueuesNotices
    self.transcriptShowsPendingQuestion = transcriptShowsPendingQuestion
    self.keepsWorkerMetadataBesideTranscript = keepsWorkerMetadataBesideTranscript
    self.toolResultsNameBackgroundTasks = toolResultsNameBackgroundTasks
  }

  /// The file the agent reads in the user's environment: the app passes its
  /// login shell's, the command-line tool its own.
  public func file(in environment: [String: String]) -> URL {
    guard let relocation, let directory = environment[relocation.variable]?.nonEmpty else {
      return file
    }
    let moved = URL(fileURLWithPath: directory, isDirectory: true)
    switch relocation {
    case .folder:
      return moved.appendingPathComponent(file.lastPathComponent)

    case .home:
      guard let underHome = file.pathComponents(under: AgentHookCatalogue.home) else { return file }
      return underHome.reduce(moved) { $0.appendingPathComponent($1) }
    }
  }

  /// The file as the settings window names it, `~` and all.
  public func displayPath(in environment: [String: String]) -> String {
    file(in: environment).path.abbreviatingHomeDirectory(home: AgentHookCatalogue.home.path)
  }
}
