import MultishellCore

/// A report over the channel read into a pane's entry and roster.
extension SessionStates {
  /// A report over the channel, `isSeen` the user looking at it. Returns what
  /// it meant once the roster is kept, `nil` for a bookkeeping tick.
  @discardableResult
  mutating func apply(
    _ report: SessionStateReport,
    pid: Int32?,
    for key: Key,
    isSeen: Bool,
  ) -> SessionNote? {
    if spendOnProgramHold(report, pid: pid, on: key) { return nil }
    if dropsStartOnWorkingPane(report, for: key) { return nil }
    let (worker, isAnotherConversation) = workerAfterReading(
      conversation: report.conversationID,
      named: report.workerChange,
      reporting: report.state,
      for: key,
    )
    let isOwnStop = report.state == .done && worker == nil
    recordRosterChanges(
      of: report,
      worker: worker,
      isAnotherConversation: isAnotherConversation,
      for: key,
    )
    if isHeldByProgram(key) {
      keepTurnUnderProgramHold(as: report, worker: worker, on: key)
      return applyWorkerToProgramHold(worker, on: key, isSeen: isSeen).map { moved in
        SessionNote(
          state: moved.state,
          message: moved.message ?? report.shownMessage,
          duration: report.duration,
        )
      }
    }
    if isHookRepeatingAnnouncedFinish(report, on: key) { return nil }
    if report.state.isUnderway { forgetAnnouncedFinish(on: key) }
    guard
      let state = applyRoster(
        to: report.state,
        worker: worker,
        turnFollows: isOwnStop && report.turnFollows == true,
        announcesRaisedPrompt: report.announcesRaisedPrompt == true,
        keepsBackgroundWork: report.keepsBackgroundWork == true,
        for: key,
      )
    else { return nil }
    switch state {
    case .idle:
      clear(key)

    case .done, .failed:
      landFinished(state, on: key, isSeen: isSeen)
      // Written again, a Stop with nothing out having landed on an empty entry.
      if isOwnStop { update(key) { $0.resumesAfterWorkers = report.resumesAfterWorkers == true } }

    case .running, .attention:
      landUnderway(state, pid: pid, on: key)
    }
    update(key) { stored in
      stored.workingIsShellCommand =
        report.isFromShellIntegration == true && stored.state == .running
    }
    let note = SessionNote(state: state, message: report.shownMessage, duration: report.duration)
    noteIfStanding(note, on: key)
    return note
  }

  /// Copilot's prompt mode starts its session after the first prompt, so a start
  /// on a pane already working is dropped before it can re-point the conversation.
  private mutating func dropsStartOnWorkingPane(
    _ report: SessionStateReport,
    for key: Key,
  ) -> Bool {
    guard report.startsSession == true, report.workerChange == nil,
      let entry = entries[key], !entry.workingIsShellCommand, entry.state?.isUnderway == true
    else { return false }
    // No turn under way: Claude's `/clear` left background work out, and this is the pane's.
    if !entry.isTurnUnderway, let conversationID = report.conversationID {
      adoptConversation(conversationID, for: key)
    }
    return true
  }

  /// What the report says of the roster, held or not: a new turn, a Stop's
  /// list, a launch or a kill.
  private mutating func recordRosterChanges(
    of report: SessionStateReport,
    worker: WorkerReport?,
    isAnotherConversation: Bool,
    for key: Key,
  ) {
    // A prompt starts a turn, so a worker no Stop saw out is gone: most agents
    // fire no hook at an interrupt, and the workers it killed send no stop.
    if report.startsTurn == true, !isAnotherConversation {
      update(key) { $0.settleTurnKeepingBackgroundWork() }
    }
    if report.state == .done, worker == nil { syncRoster(toStop: report, for: key) }
    if let worker { syncRoster(toWorkersStop: report, stopping: worker.id, for: key) }
    if let launched = report.launched { update(key) { $0.roster.recordLaunch(launched) } }
    if let killed = report.killedTaskID {
      update(key) { stored in
        stored.forgetPrompts(ofWorkers: stored.roster.recordKill(killed))
      }
    }
  }

  /// The workers an agent's own Stop lists are all that is out; with no
  /// list, or one cut at the cap, its background shells are only added.
  private mutating func syncRoster(toStop report: SessionStateReport, for key: Key) {
    let backgroundShells = report.backgroundShells ?? []
    update(key) { stored in
      if let workersOut = report.completeWorkersOut {
        stored.forgetPrompts(
          ofWorkers: stored.roster.keepOnly(workersOut, shells: backgroundShells)
        )
      } else {
        stored.roster.recordShells(backgroundShells)
      }
      stored.resumesAfterWorkers = report.resumesAfterWorkers == true
    }
  }

  /// A worker's stop lists the agent's background work, which ends what an
  /// earlier list named and this one leaves out.
  private mutating func syncRoster(
    toWorkersStop report: SessionStateReport,
    stopping workerID: String,
    for key: Key,
  ) {
    guard let workersOut = report.completeWorkersOut else { return }
    update(key) { stored in
      stored.forgetPrompts(
        ofWorkers: stored.roster.keepOnlyListedOut(workersOut, stopping: workerID)
      )
    }
  }

  /// A report's worker once its conversation is read: a worker's end can
  /// hand back the pane's own id, and another conversation is a worker.
  private mutating func workerAfterReading(
    conversation conversationID: String?,
    named worker: WorkerReport?,
    reporting state: SessionState,
    for key: Key,
  ) -> (worker: WorkerReport?, isAnotherConversation: Bool) {
    guard let conversationID else { return (worker, false) }
    // A worker's end names the conversation it ran under: the pane's own, where
    // a pane that heard the worker first took the worker for its own.
    if let ending = worker, ending.phase == .ended, ownConversationIDs[key] == ending.id {
      ownConversationIDs[key] = conversationID
      update(key) { $0.roster.forget(conversationID) }
    }
    guard worker == nil,
      let worker = self.worker(inConversation: conversationID, reporting: state, for: key)
    else { return (worker, false) }
    return (worker, true)
  }

  /// The worker a report of another conversation's is, or `nil` for the
  /// pane's own. Only the pane's own sends a start, an end or a Stop.
  private mutating func worker(
    inConversation conversation: String,
    reporting state: SessionState,
    for key: Key,
  ) -> WorkerReport? {
    let own = ownConversationIDs[key]
    guard own == nil || state == .idle || state.isFinished else {
      return own == conversation ? nil : WorkerReport(id: conversation, phase: .working)
    }
    adoptConversation(conversation, for: key)
    return nil
  }

  /// A new conversation of the pane's, cleared or started without a
  /// SessionStart, was read as a worker until now.
  private mutating func adoptConversation(_ conversation: String, for key: Key) {
    if let own = ownConversationIDs[key], own != conversation {
      update(key) { $0.roster.forget(conversation) }
    }
    ownConversationIDs[key] = conversation
  }
}
