import Foundation
import TestScratch
import Testing

@testable import MultishellAppCore
@testable import MultishellCore

@Suite @MainActor
struct AppModelFileDropTests {
  private func pastedText(
    _ urls: [URL],
    in harness: Harness,
    into id: TerminalSession.ID,
  ) -> String? {
    harness.engine.delegate?.terminalHost(harness.engine, textForPastedFiles: urls, in: id)
  }

  @Test func filesDroppedOnAShellArriveAsQuotedPaths() {
    let (harness, session) = Harness.withOnePane()

    let dropped = harness.model.dropFiles(
      [harness.main.folder.appendingPathComponent("a.swift")],
      into: session.id,
      takingFocus: true,
    )

    #expect(dropped)
    #expect(harness.engine.pasted.count == 1)
    #expect(harness.engine.pasted[0].id == session.id)
    #expect(harness.engine.pasted[0].text == "\(harness.main.folder.path)/a.swift ")
  }

  @Test func filesDroppedOnAClaudeCodeTabArriveAsMentions() {
    let harness = Harness()
    harness.model.select(harness.main)
    harness.store.openTab(
      in: harness.main.id,
      title: "Claude Code",
      agentID: AgentCatalogue.claudeID,
    )
    harness.model.reconcileSessions(takingFocus: true)
    guard let session = harness.model.workspace.sessions(in: harness.main.id).last else {
      Issue.record("the agent tab has a session")
      return
    }

    let dropped = harness.model.dropFiles(
      [
        harness.main.folder.appendingPathComponent("Sources/App.swift"),
        harness.main.folder.appendingPathComponent("README.md"),
      ],
      into: session.id,
      takingFocus: true,
    )

    #expect(dropped)
    #expect(harness.engine.pasted.map(\.text) == ["@Sources/App.swift @README.md "])
  }

  /// The common case: the user types `claude` at a plain shell prompt, so
  /// the tab has no agent id and the hooks are what say who is there.
  @Test func filesDroppedOnAnAgentStartedByHandArriveAsMentions() {
    let (harness, session) = Harness.withOnePane()
    #expect(session.agentID == nil, "a plain shell tab")

    harness.messageSource.send(
      SessionStateReport(
        state: .idle,
        sessionID: session.id,
        pid: ProcessInfo.processInfo.processIdentifier,
        agentID: AgentCatalogue.claudeID,
      )
    )
    harness.model.dropFiles(
      [harness.main.folder.appendingPathComponent("Sources/App.swift")],
      into: session.id,
      takingFocus: true,
    )

    #expect(harness.engine.pasted.map(\.text) == ["@Sources/App.swift "])
  }

  @Test func aMentionIsRelativeToTheDirectoryTheAgentReportsRunningIn() {
    let (harness, session) = Harness.withOnePane()

    harness.messageSource.send(
      SessionStateReport(
        state: .idle,
        sessionID: session.id,
        workingDirectory: harness.main.folder.appendingPathComponent("Sources").path,
        pid: ProcessInfo.processInfo.processIdentifier,
        agentID: AgentCatalogue.claudeID,
      )
    )
    harness.model.dropFiles(
      [harness.main.folder.appendingPathComponent("Sources/App.swift")],
      into: session.id,
      takingFocus: true,
    )

    #expect(harness.engine.pasted.map(\.text) == ["@App.swift "])
  }

  /// And when it quits, the prompt is the shell's again. Claude's hooks
  /// report its own pid, so a pid that has left the table is the signal.
  @Test func anAgentThatHasQuitLeavesThePaneAPlainShell() {
    let (harness, session) = Harness.withOnePane()

    harness.messageSource.send(
      SessionStateReport(
        state: .done,
        sessionID: session.id,
        pid: deadPID(),
        agentID: AgentCatalogue.claudeID,
      )
    )
    harness.model.dropFiles(
      [harness.main.folder.appendingPathComponent("a.swift")],
      into: session.id,
      takingFocus: true,
    )

    #expect(harness.engine.pasted.map(\.text) == ["\(harness.main.folder.path)/a.swift "])
  }

  @Test func anAgentThisBuildDoesNotKnowGetsAPlainPath() {
    let (harness, session) = Harness.withOnePane()

    harness.messageSource.send(
      SessionStateReport(
        state: .running,
        sessionID: session.id,
        pid: ProcessInfo.processInfo.processIdentifier,
        agentID: "future-agent",
      )
    )
    harness.model.dropFiles(
      [harness.main.folder.appendingPathComponent("a.swift")],
      into: session.id,
      takingFocus: true,
    )

    #expect(harness.engine.pasted.map(\.text) == ["\(harness.main.folder.path)/a.swift "])
  }

  @Test func aDropFocusesThePaneItLandedIn() {
    let (harness, onlyPane) = Harness.withOnePane()
    let first = onlyPane.id
    harness.model.splitActivePane(.horizontal)
    guard let second = harness.model.workspace.activeTab(in: harness.main.id)?.focusedSessionID,
      second != first
    else {
      Issue.record("the split made a second pane and focused it")
      return
    }

    harness.model.dropFiles(
      [harness.main.folder.appendingPathComponent("a.swift")],
      into: first,
      takingFocus: true,
    )

    #expect(harness.model.workspace.activeTab(in: harness.main.id)?.focusedSessionID == first)
    #expect(harness.engine.focused.last == first)
  }

  /// A promised drag's files land after the drop, when the user may have moved on. Taking
  /// the focus then would switch the worktree's tab and save that.
  @Test func aDropWhoseFilesArrivedLateDoesNotTakeTheFocusBack() {
    let (harness, onlyPane) = Harness.withOnePane()
    let first = onlyPane.id
    harness.model.splitActivePane(.horizontal)
    guard let second = harness.model.workspace.activeTab(in: harness.main.id)?.focusedSessionID,
      second != first
    else {
      Issue.record("the split made a second pane and focused it")
      return
    }

    let dropped = harness.model.dropFiles(
      [harness.main.folder.appendingPathComponent("a.swift")],
      into: first,
      takingFocus: false,
    )

    #expect(dropped, "the files are still pasted where they were dropped")
    #expect(harness.engine.pasted.last?.id == first)
    #expect(harness.model.workspace.activeTab(in: harness.main.id)?.focusedSessionID == second)
    #expect(harness.engine.focused.last != first)
  }

  @Test func aDropOnATabWithNoShellRunningIsRefused() {
    let harness = Harness()
    // A tab in a worktree that has never been visited has no shell: nothing
    // is warm until it is selected.
    guard let tab = harness.store.openTab(in: harness.feature.id) else {
      Issue.record("the tab opened")
      return
    }
    let session = tab.focusedSessionID

    let dropped = harness.model.dropFiles(
      [harness.feature.folder.appendingPathComponent("a.swift")],
      into: session,
      takingFocus: true,
    )

    #expect(!dropped)
    #expect(!harness.model.acceptsFileDrop(into: session))
    #expect(harness.engine.pasted.isEmpty)
  }

  @Test func aDropOfNoFilesOrOnlyUnpastableNamesIsRefused() {
    let (harness, session) = Harness.withOnePane()
    #expect(!harness.model.dropFiles([], into: session.id, takingFocus: true))
    #expect(
      !harness.model.dropFiles(
        [harness.main.folder.appendingPathComponent("two\nlines.md")],
        into: session.id,
        takingFocus: true,
      ),
      "a name a terminal would act on leaves nothing to paste",
    )
    #expect(harness.engine.pasted.isEmpty)
  }

  /// A session whose surface never came up takes no text, and the drag is told so rather
  /// than the files going nowhere.
  @Test func aDropTheEngineCouldNotTakeIsRefused() {
    let (harness, session) = Harness.withOnePane()
    harness.engine.liveSessionIDs.remove(session.id)

    #expect(
      !harness.model.dropFiles(
        [harness.main.folder.appendingPathComponent("a.swift")],
        into: session.id,
        takingFocus: true,
      )
    )
    #expect(harness.engine.pasted.isEmpty)
    #expect(
      harness.model.workspace.activeTab(in: harness.main.id)?.focusedSessionID == session.id,
      "and nothing else moved",
    )
  }

  @Test func filesPastedAtAShellAreQuotedPathsWithNoTrailingSpace() {
    let (harness, session) = Harness.withOnePane()

    let text = pastedText(
      [harness.main.folder.appendingPathComponent("My Notes.md")],
      in: harness,
      into: session.id,
    )

    #expect(text == "'\(harness.main.folder.path)/My Notes.md'")
  }

  @Test func filesPastedAtAClaudeCodeTabAreMentions() {
    let harness = Harness()
    harness.model.select(harness.main)
    harness.store.openTab(
      in: harness.main.id,
      title: "Claude Code",
      agentID: AgentCatalogue.claudeID,
    )
    harness.model.reconcileSessions(takingFocus: true)
    guard let session = harness.model.workspace.sessions(in: harness.main.id).last else {
      Issue.record("the agent tab has a session")
      return
    }

    let text = pastedText(
      [
        harness.main.folder.appendingPathComponent("Sources/App.swift"),
        URL(fileURLWithPath: "/elsewhere/shot one.png"),
      ],
      in: harness,
      into: session.id,
    )

    #expect(text == "@Sources/App.swift @/elsewhere/shot\\ one.png")
  }

  @Test func filesPastedIntoASessionTheWorkspaceNoLongerHasStillTypeQuotedPaths() {
    let (harness, _) = Harness.withOnePane()

    let text = pastedText([URL(fileURLWithPath: "/tmp/a b")], in: harness, into: UUID())

    #expect(text == "'/tmp/a b'")
  }
}
