/// One event an agent's hooks are asked for, and what it says the session
/// is doing.
struct AgentHookEvent: Hashable, Sendable {
  /// Whether the agent's background work outlives an Idle event, by the
  /// `reason` its payload gives where that decides.
  enum BackgroundWorkSurvival: Hashable, Sendable {
    case never
    case always
    case whenReason(String)
  }

  /// What the settings file calls the event.
  let name: String
  /// What the payload calls it, usually the same word. Copilot takes
  /// `notification` in its file and reports `Notification`.
  let reportedName: String
  let state: SessionState
  /// Which occurrences of the event to ask for, where the agent can filter
  /// them and only some of them mean what we are after.
  let matcher: String?
  /// Whether the event means waiting only in a mode that stops for the user;
  /// see Docs/design/agents/reports-and-hooks.md.
  let meansWaitingOnlyWhenPrompting: Bool
  /// Which notification types this event does not stand for, where all arrive
  /// on one. A deny list; see Docs/design/agents/reports-and-hooks.md.
  let ignoredNotificationTypes: Set<String>
  /// Whether the event moves the dot and says nothing else, for the second
  /// of two events standing for one thing.
  let isSilent: Bool
  /// Whether the event names no worker though it may announce a worker's
  /// prompt, which a silent request already raised.
  let announcesRaisedPrompt: Bool
  /// What the event says about the subagent its payload names: its start or
  /// its end. Any other event naming one is a tool call inside it.
  let subagentPhase: WorkerReport.Phase?
  /// Whether the event is a prompt starting a turn, after which nothing of
  /// the last turn is still out.
  let isPrompt: Bool
  /// Where the agent caps this event's hooks below the usual timeout.
  let timeoutSeconds: Int?
  /// Whether this is the agent's session starting, which moves nothing from
  /// a turn already under way.
  let startsSession: Bool
  /// Claude's interrupt stops only the turn, and its `/clear` ends a session
  /// that its background agents carry on into.
  private let backgroundWorkSurvival: BackgroundWorkSurvival

  init(
    _ name: String,
    _ state: SessionState,
    reportedName: String? = nil,
    matcher: String? = nil,
    ignoredNotificationTypes: Set<String> = [],
    meansWaitingOnlyWhenPrompting: Bool = false,
    isSilent: Bool = false,
    announcesRaisedPrompt: Bool = false,
    subagentPhase: WorkerReport.Phase? = nil,
    isPrompt: Bool = false,
    startsSession: Bool = false,
    backgroundWorkSurvival: BackgroundWorkSurvival = .never,
    timeoutSeconds: Int? = nil,
  ) {
    self.name = name
    self.reportedName = reportedName ?? name
    self.state = state
    self.matcher = matcher
    self.ignoredNotificationTypes = ignoredNotificationTypes
    self.meansWaitingOnlyWhenPrompting = meansWaitingOnlyWhenPrompting
    self.isSilent = isSilent
    self.announcesRaisedPrompt = announcesRaisedPrompt
    self.subagentPhase = subagentPhase
    self.isPrompt = isPrompt
    self.timeoutSeconds = timeoutSeconds
    self.startsSession = startsSession
    self.backgroundWorkSurvival = backgroundWorkSurvival
  }

  func keepsBackgroundWork(for payload: AgentHookPayload) -> Bool {
    switch backgroundWorkSurvival {
    case .never: false
    case .always: true
    case .whenReason(let reason): payload.reason == reason
    }
  }

  /// Whether this is the agent's own prompt starting a turn: one inside a
  /// worker, should an agent ever send one, starts nothing of the agent's.
  func startsTurn(for payload: AgentHookPayload) -> Bool {
    isPrompt && workerChange(for: payload) == nil
  }

  /// The roster change this event and payload amount to, or nothing for the
  /// main thread's.
  func workerChange(for payload: AgentHookPayload) -> WorkerReport? {
    let type = payload.subagentType
    guard let phase = subagentPhase else {
      // Any other event is a tool call, which is a worker's only where one
      // is named: an agent's own carries no id.
      guard let id = payload.subagentID else { return nil }
      return WorkerReport(id: id, phase: .working, type: type)
    }
    // A start or an end moved the roster by one, so one naming nobody takes
    // an unnamed place; read as the agent's own it leaves a worker over.
    let id = payload.subagentID ?? WorkerReport.anonymousID
    return WorkerReport(id: id, phase: phase, type: type)
  }
}
