import Foundation
import MultishellCore
import Testing

@testable import MultishellAppCore

/// Claude Code's `Stop` ends its main loop while background subagents still work; their
/// own end is a separate event. See Docs/design/agents/background-work.md.
extension SessionStatesTests {
  @Test func doneWaitsForTheLastWorkerOutRatherThanTheMainLoopStopping() {
    var states = SessionStates()
    _ = report(&states, .running, started("w1"))
    _ = report(&states, .running, started("w2"))

    #expect(report(&states, .done) == .running, "two are still working")
    #expect(states[.session(a)] == .running)

    #expect(report(&states, .running, ended("w1")) == .running, "one to go")
    #expect(report(&states, .running, ended("w2")) == .done, "the last one out pays it")
    #expect(states[.session(a)] == .done)
    #expect(workersOut(states).isEmpty)
  }

  @Test func aWorkersStopListEndsTheListedWorkersItLeavesOutAndNoOther() {
    var states = SessionStates()
    func stop(of worker: WorkerReport, out: [String]) {
      _ = report(
        &states,
        .init(
          state: .running,
          worker: worker,
          workersOut: out.map { WorkerReport(id: $0, phase: .working) },
        ),
      )
    }
    _ = report(&states, .running, started("a0"))
    _ = report(&states, .running, started("a1"))
    _ = report(&states, .running, started("f1"))
    let paused = WorkerReport(id: "a0", phase: .working, isPaused: true)
    stop(of: paused, out: ["a0", "a1"])
    #expect(workersOut(states) == ["a0", "a1", "f1"])

    stop(of: ended("a1"), out: ["a0"])
    stop(of: paused, out: ["a0"])
    stop(of: ended("x9"), out: [])
    #expect(workersOut(states) == ["f1"], "a0 listed itself until its run returned")
  }

  @Test func aKilledWorkerPaysTheDoneAndStaysListedAsFailedUntilSwept() {
    var states = SessionStates()
    let out = [WorkerReport(id: "a0", phase: .working)]
    _ = report(&states, .running, started("a0"))
    #expect(report(&states, .init(state: .done, workersOut: out)) == .running)
    let killed = WorkerReport(id: "a0", phase: .ended, hasFailed: true)
    #expect(report(&states, .init(state: .running, worker: killed, workersOut: [])) == .done)
    #expect(states.workers(.session(a)).map(\.shownState) == [.failed])

    let failedAt = Date(timeIntervalSince1970: 1_000)
    states.stampChanges(against: SessionStates(), at: failedAt)
    states.removeFailedWorkers(failedBefore: failedAt.addingTimeInterval(1))
    #expect(workersOut(states).isEmpty)
  }

  @Test func aWorkerLaunchedInsideAnotherArrivesUnderItBeforeItsOwnFirstReport() {
    var states = SessionStates()
    _ = report(&states, .running, started("a0"))
    _ = report(
      &states,
      .init(
        state: .running,
        worker: working("a0"),
        launched: WorkerReport(id: "a1", phase: .started, type: "Explore", parentID: "a0"),
      ),
    )
    #expect(states.workers(.session(a)).nested.map(\.depth) == [0, 1])
  }

  @Test func backgroundWorkLaunchedAfterTheStopSurvivesTheHandBackPrompt() {
    var states = SessionStates()
    let launchedByAgent = WorkerReport(id: "a0", phase: .started)
    _ = report(&states, .init(state: .running, launched: launchedByAgent))
    _ = report(
      &states,
      .init(state: .done, workersOut: [WorkerReport(id: "a0", phase: .working)]),
    )
    _ = report(
      &states,
      .init(
        state: .running,
        worker: working("a0"),
        launched: WorkerReport(id: "a1", phase: .started, parentID: "a0"),
      ),
    )
    _ = report(&states, .init(state: .running, startsTurn: true))

    #expect(workersOut(states) == ["a0", "a1"])
    #expect(states.workers(.session(a)).nested.map(\.depth) == [0, 1])
  }

  @Test func aWorkersOwnStopArrivingAfterTheDoneLeavesTheDone() {
    var states = SessionStates()
    let launch = WorkerReport(id: "a0", phase: .started)
    _ = report(&states, .init(state: .running, launched: launch))
    #expect(report(&states, .init(state: .done, workersOut: [])) == .done)

    let lateStop = WorkerReport(id: "a0", phase: .working, isPaused: true)
    #expect(report(&states, .init(state: .running, worker: lateStop, workersOut: [])) == nil)
    #expect(states[.session(a)] == .done)
    #expect(workersOut(states).isEmpty)
  }

  @Test func aKilledWorkerTakesItsPromptWithItWhicheverWayTheKillIsRead() {
    let launches = [
      WorkerReport(id: "a0", phase: .started), WorkerReport(id: "a1", phase: .started),
    ]
    let kills: [SessionStateReport] = [
      .init(state: .running, killedTaskID: "a0"),
      .init(
        state: .running,
        worker: WorkerReport(id: "a1", phase: .working, isPaused: true),
        workersOut: [WorkerReport(id: "a1", phase: .working)],
      ),
    ]
    for kill in kills {
      var states = SessionStates()
      for launch in launches { _ = report(&states, .init(state: .running, launched: launch)) }
      _ = report(&states, .init(state: .running, worker: working("a1"), workersOut: launches))
      _ = report(&states, .attention, working("a0"))
      #expect(states[.session(a)] == .attention)

      _ = report(&states, kill)
      #expect(states[.session(a)] == .running, "\(kill)")
    }
  }

  @Test func anAgentThatReportsNoWorkersIsUnaffected() {
    var states = SessionStates()
    #expect(report(&states, .running) == .running)
    #expect(report(&states, .done) == .done, "no roster, so Done is Done as it always was")
    #expect(states[.session(a)] == .done)
  }

  @Test func aSessionEndingOrFailingSettlesTheTurnWhateverIsStillOut() {
    for ending in [SessionState.idle, .failed] {
      var states = SessionStates()
      _ = report(&states, .running, started("w1"))
      _ = report(&states, .done)
      #expect(report(&states, ending) == ending)
      #expect(workersOut(states).isEmpty, "\(ending): nothing is out")
      #expect(report(&states, .running, ended("w1")) == nil, "\(ending)")
      #expect(states[.session(a)] == (ending == .failed ? .failed : nil), "\(ending)")
    }
  }

  @Test func anIdleThatKeepsBackgroundWorkEndsOnlyTheForegroundWorkers() {
    var states = SessionStates()
    _ = report(
      &states,
      .init(state: .running, launched: WorkerReport(id: "bg", phase: .started)),
    )
    _ = report(&states, .running, started("fg"))

    #expect(report(&states, .init(state: .idle, keepsBackgroundWork: true)) == .running)
    #expect(workersOut(states) == ["bg"])
    let pausedAtItsStop = WorkerReport(id: "bg", phase: .working, isPaused: true)
    _ = report(
      &states,
      .init(state: .running, worker: pausedAtItsStop, workersOut: [working("bg")]),
    )
    _ = report(&states, .init(state: .running, startsTurn: true))
    #expect(report(&states, .init(state: .done, workersOut: [])) == .done)
    #expect(states.workers(.session(a)).isEmpty)
  }

  @Test func theConversationAClearStartsWithBackgroundWorkOutIsThePanesOwn() {
    var states = SessionStates()
    _ = report(&states, .init(state: .running, startsTurn: true, conversationID: "old"))
    _ = report(
      &states,
      .init(state: .done, conversationID: "old", workersOut: [working("bg")]),
    )
    _ = report(
      &states,
      .init(state: .idle, conversationID: "old", keepsBackgroundWork: true),
    )
    _ = report(&states, .init(state: .idle, startsSession: true, conversationID: "new"))
    _ = report(&states, .init(state: .running, startsTurn: true, conversationID: "new"))

    #expect(workersOut(states) == ["bg"])
  }

  @Test func anIdleThatKeepsBackgroundWorkWithNoneOutClearsThePane() {
    var states = SessionStates()
    _ = report(&states, .running, started("fg"))

    #expect(report(&states, .init(state: .idle, keepsBackgroundWork: true)) == .idle)
    #expect(states[.session(a)] == nil)
    #expect(workersOut(states).isEmpty)
  }

  @Test func aStopWithNoWorkerOutIsStillDoneAfterAWorkerHasComeAndGone() {
    var states = SessionStates()
    _ = report(&states, .running, started("w1"))
    _ = report(&states, .running, ended("w1"))
    #expect(report(&states, .done) == .done)
  }

  /// A Stop that names a worker, which no agent documents, is the agent's
  /// Stop: it puts no phantom on the roster to hold the Done for.
  @Test func anAgentsOwnStateNamingAWorkerAddsNoneToTheRoster() {
    var states = SessionStates()
    _ = report(&states, .running)
    #expect(report(&states, .done, working("w1")) == .done)
    #expect(workersOut(states).isEmpty)
  }

  /// A worker ending with none out cannot put the roster in debt, or the
  /// next turn's Done would be owed forever; nor is it work on an idle pane.
  @Test func aStrayWorkerEndingLeavesNothingOwedAndMovesNothing() {
    var states = SessionStates()
    #expect(report(&states, .running, ended("w1")) == nil)
    #expect(states.showsNothing)
    #expect(report(&states, .done) == .done)
  }

  @Test func theRosterIsKeptByIDInOrderOfArrival() {
    var states = SessionStates()
    _ = report(&states, .running, started("w1"))
    _ = report(&states, .running, started("w1"))
    _ = report(&states, .running, working("w2"))
    _ = report(&states, .running, started("w3", type: "Plan"))
    #expect(workersOut(states) == ["w1", "w2", "w3"])
    #expect(states.workers(.session(a)).map(\.type) == ["Explore", "Explore", "Plan"])

    _ = report(&states, .running, ended("w2"))
    #expect(workersOut(states) == ["w1", "w3"])
    _ = report(&states, .running, ended("nobody"))
    #expect(workersOut(states) == ["w1", "w3"], "an end for a worker never seen takes nothing")
  }

  /// Copilot names a worker and gives no id, so two of one kind share a roster
  /// place. The second start counts, so the first stop pays no Done.
  @Test func twoWorkersUnderOneNameTakeTwoEndsToPayADone() {
    var states = SessionStates()
    _ = report(&states, .running)
    report(&states, .init(state: .done))

    _ = report(&states, .running, started("code-review"))
    _ = report(&states, .running, started("code-review"))
    #expect(workersOut(states) == ["code-review"], "one place on the roster")
    _ = report(&states, .running, working("code-review"))

    #expect(report(&states, .running, ended("code-review")) == .running, "one is still out")
    #expect(workersOut(states) == ["code-review"])
    #expect(report(&states, .running, ended("code-review")) == .done)
    #expect(workersOut(states).isEmpty)
  }

  /// Two workers under one name are two workers: the chip says two where the
  /// roster holds one place for them, or a pane reads as half as busy as it is.
  @Test func theChipCountsWorkersAndNotRosterPlaces() {
    var states = SessionStates()
    _ = report(&states, .running, started("code-review"))
    _ = report(&states, .running, started("code-review"))
    _ = report(&states, .running, started("w1"))
    let workers = states.workers(.session(a))
    #expect(workers.count == 2, "two places")
    #expect(workers.workerCount == 3, "three workers")
    #expect(workers.chipCount == 3, "the chip shows the workers")
    #expect(workers.first?.occurrenceText == t("worker.occurrences", 2))
    #expect(workers.last?.occurrenceText == nil, "a place of one says nothing")

    _ = report(&states, .running, ended("code-review"))
    #expect(states.workers(.session(a)).workerCount == 2)
  }

  /// A stop naming no worker still lets one go; read as the agent's own report, the place
  /// would stand all turn and the Done its Stop owed would never be paid.
  @Test func anEndThatNamesNoWorkerTakesOneOffTheRoster() {
    var states = SessionStates()
    _ = report(&states, .running, started("w1"))
    _ = report(&states, .done)
    #expect(states[.session(a)] == .running, "the Done is held while one is out")

    let unnamed = WorkerReport(id: WorkerReport.anonymousID, phase: .ended)
    #expect(report(&states, .running, unnamed) == .done, "the last one out pays it")
    #expect(workersOut(states).isEmpty)
  }

  /// So the sidebar and a list open over it are not re-rendered per call.
  @Test func aWorkersToolCallsLeaveTheRosterAsItWas() {
    var states = SessionStates()
    _ = report(&states, .running, started("w1"))
    let before = states
    #expect(report(&states, .running, working("w1")) == .running)
    #expect(states == before)
  }

  /// A worker's start time is stamped as a state's is, by the model's one
  /// clock, and a later report about it does not reset it.
  @Test func aWorkerIsStampedOnceAtItsFirstReport() {
    var states = SessionStates()
    let before = SessionStates()
    _ = report(&states, .running, started("w1"))
    let first = Date(timeIntervalSince1970: 1000)
    states.stampChanges(against: before, at: first)
    #expect(states.workers(.session(a)).first?.startedAt == first)

    let stamped = states
    _ = report(&states, .running, working("w1"))
    states.stampChanges(against: stamped, at: first.addingTimeInterval(30))
    #expect(states.workers(.session(a)).first?.startedAt == first, "it moved, its start did not")
  }

  /// A helper from before workers had names writes a count: each `1` is a worker
  /// of its own and each `-1` takes the last of them.
  @Test func anOlderHelpersCountIsKeptAsUnnamedWorkers() {
    var states = SessionStates()
    let anonymous = WorkerReport.anonymousID
    _ = report(&states, .running, WorkerReport(id: anonymous, phase: .started))
    _ = report(&states, .running, WorkerReport(id: anonymous, phase: .started))
    _ = report(&states, .running, started("w1"))
    #expect(states.workers(.session(a)).count == 3)
    #expect(states.workers(.session(a)).map(\.type) == [nil, nil, "Explore"])

    _ = report(&states, .running, ended(anonymous))
    #expect(states.workers(.session(a)).map(\.type) == [nil, "Explore"])
    _ = report(&states, .done)
    _ = report(&states, .running, ended("w1"))
    #expect(states[.session(a)] == .running, "an unnamed one is still out")
    #expect(report(&states, .running, ended(anonymous)) == .done)
  }

  @Test func aWorkerOutLiftsADoneToWorkingAndTheLastOutPaysItBack() {
    var states = SessionStates()
    _ = report(&states, .running)
    report(&states, .init(state: .done, message: "all green"))

    #expect(report(&states, .running, started("w1")) == .running)
    #expect(states[.session(a)] == .running)
    #expect(report(&states, .running, working("w1")) == .running)
    #expect(report(&states, .running, ended("w1")) == .done, "the Done it displaced comes back")
    #expect(states[.session(a)] == .done)
  }

  /// No Done was displaced, so none is owed.
  @Test func aWorkerOutLiftsNothingToWorkingAndTheLastOutClearsIt() {
    var states = SessionStates()
    #expect(report(&states, .running, started("w1")) == .running)
    #expect(states[.session(a)] == .running)
    #expect(report(&states, .running, ended("w1")) == .idle)
    #expect(states[.session(a)] == nil)
    #expect(states.showsNothing, "nothing left behind")
  }

  @Test func anAgentsOwnWorkingOutlivesTheWorkerThatLiftedIt() {
    var states = SessionStates()
    _ = report(&states, .running, started("w1"))
    #expect(report(&states, .running) == .running)
    #expect(report(&states, .running, ended("w1")) == .running)
    #expect(states[.session(a)] == .running, "the agent said so itself")
    #expect(report(&states, .done) == .done)
  }

  @Test func aWorkerFirstSeenAtAToolCallLiftsAsAStartDoes() {
    var overDone = SessionStates()
    _ = report(&overDone, .running)
    _ = report(&overDone, .done)
    #expect(report(&overDone, .running, working("w1")) == .running)
    #expect(report(&overDone, .running, ended("w1")) == .done)

    var overNothing = SessionStates()
    #expect(report(&overNothing, .running, working("w1")) == .running)
    #expect(report(&overNothing, .running, ended("w1")) == .idle)
    #expect(overNothing.showsNothing)
  }

  /// The agent died with a worker out, so no SubagentStop or SessionEnd
  /// arrives to settle it; the shell's own end of that command has to.
  @Test func theShellsCommandEndingSettlesWorkersItsDeadAgentLeftOut() {
    var engineFirst = SessionStates()
    _ = report(&engineFirst, .running, started("w1"))
    engineFirst.noteCommandFinished(in: a, exitCode: 0, isSeen: false)
    #expect(workersOut(engineFirst).isEmpty)
    #expect(report(&engineFirst, .done) == .done, "the shell's own done is not held for a worker")
    #expect(engineFirst[.session(a)] == .done)

    var socketFirst = SessionStates()
    _ = report(&socketFirst, .running, started("w1"))
    _ = report(&socketFirst, .done)
    socketFirst.noteCommandFinished(in: a, exitCode: 0, isSeen: false)
    _ = report(&socketFirst, .running)
    #expect(report(&socketFirst, .done) == .done, "the next session owes nothing from the last")
  }

  @Test func anAgentWhoseProcessIsGoneOwesNothing() {
    var states = SessionStates()
    _ = report(&states, .running, started("w1"))
    _ = report(&states, .done)
    states.noteProcessGone(99)
    #expect(workersOut(states).isEmpty)
    #expect(report(&states, .done) == .done, "the held Done went with the process")
  }

  /// An agent fires no hook on Ctrl+C and the workers it killed send no stop, so
  /// the next prompt drops a worker no Stop saw out.
  @Test func aNewTurnClearsWhatTheLastTurnOwedButKeepsWhatItsStopSawOut() {
    var states = SessionStates()
    _ = report(&states, .running, started("w1"))
    _ = report(&states, .done)
    #expect(states[.session(a)] == .running, "held for the worker")

    #expect(
      report(&states, .init(state: .running, startsTurn: true))
        == .running
    )
    #expect(workersOut(states) == ["w1"], "a background worker outlives the turn")
    #expect(report(&states, .done) == .running, "and holds the next Stop")
    #expect(report(&states, .running, ended("w1")) == .done, "until it ends")

    var lifted = SessionStates()
    _ = report(&lifted, .running, started("w1"))
    report(&lifted, .init(state: .running, startsTurn: true))
    #expect(lifted[.session(a)] == .running, "the agent's own Working now")
    #expect(report(&lifted, .running, ended("w1")) == .running, "a late end takes nothing back")
  }

  /// Hooks are separate processes over a socket, so a main-thread event can
  /// land after the Stop it preceded. The Done owed to the workers survives it.
  @Test func aHeldDoneOutlivesTheAgentsOwnLaterWorking() {
    var states = SessionStates()
    _ = report(&states, .running, started("w1"))
    #expect(report(&states, .done) == .running, "held for the worker")
    #expect(report(&states, .running) == .running, "a main-thread hook overtaking the Stop")
    #expect(report(&states, .running, ended("w1")) == .done, "the Done is still owed")
    #expect(states[.session(a)] == .done)
  }

  /// A fresh place per call would grow the roster all turn.
  @Test func anUnnamedWorkersToolCallTakesAPlaceAlreadyOut() {
    var states = SessionStates()
    let call = WorkerReport(id: WorkerReport.anonymousID, phase: .working)
    _ = report(&states, .running, call)
    _ = report(&states, .running, call)
    #expect(workersOut(states).count == 1)
  }

  @Test func theUsersClearTakesTheRoster() {
    var states = SessionStates()
    _ = report(&states, .running, started("w1"))
    states.clear(.session(a))
    #expect(workersOut(states).isEmpty)
    #expect(states.showsNothing)
  }
}
