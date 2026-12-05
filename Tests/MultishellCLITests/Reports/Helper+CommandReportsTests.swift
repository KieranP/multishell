import Foundation
import TestScratch
import Testing

@testable import MultishellCore
@testable import MultishellProcess

/// The shell's `command-started` and `command-finished`, run as the built
/// binary against a real socket.
@Suite(.serialized)
struct HelperCommandReportsTests {
  @Test func commandStartedAndFinishedMapToRunningDoneAndFailed() async throws {
    let listener = try ReportListener()
    defer { listener.stop() }
    let socket = listener.socket
    let recorder = listener.recorder
    let session = UUID()
    let environment = [
      "MULTISHELL_SOCKET": socket.path, "MULTISHELL_PANE_ID": session.uuidString,
      "MULTISHELL_WORKTREE_PATH": "/w/repo",
    ]

    #expect(
      try await HelperBinary.run(["command-started", "--pid", "4242"], environment: environment)
        .succeeded
    )
    #expect(
      try await HelperBinary.run(
        ["command-finished", "--exit", "0", "--duration", "3.5"],
        environment: environment,
      )
      .succeeded
    )
    #expect(
      try await HelperBinary.run(["command-finished", "--exit", "2"], environment: environment)
        .succeeded
    )
    #expect(
      try await HelperBinary.run(["command-finished", "--exit", "130"], environment: environment)
        .succeeded
    )

    try await waitUntil { recorder.received.count == 4 }
    let states = recorder.received.compactMap { SessionStateReport.parse($0)?.state }
    #expect(states == [.running, .done, .failed, .done], "signals are not failures")
    #expect(SessionStateReport.parse(recorder.received[1])?.duration == 3.5)
    #expect(SessionStateReport.parse(recorder.received[2])?.duration == nil)
    #expect(SessionStateReport.parse(recorder.received[0])?.sessionID == session)
    #expect(SessionStateReport.parse(recorder.received[0])?.workingDirectory == "/w/repo")
    #expect(
      SessionStateReport.parse(recorder.received[0])?.pid == 4242,
      "the shell's pid, so a shell that exits mid-command clears its Working",
    )
    #expect(
      recorder.received.allSatisfy { SessionStateReport.parse($0)?.isFromShellIntegration == true },
      "both are the shell's own, which is what may take an agent's mark back",
    )

    #expect(try await HelperBinary.run(["state", "running"], environment: environment).succeeded)
    try await waitUntil { recorder.received.count == 5 }
    try #require(recorder.received.count == 5)
    #expect(
      SessionStateReport.parse(recorder.received[4])?.isFromShellIntegration == nil,
      "and a script of the user's is not, whatever state it reports",
    )
  }

  @Test func aMissingExitOrANumberThatIsNoneIsAUsageErrorThatReportsNothing() async throws {
    let listener = try ReportListener()
    defer { listener.stop() }
    let environment = [
      "MULTISHELL_SOCKET": listener.socket.path, "MULTISHELL_PANE_ID": UUID().uuidString,
    ]

    for line in [
      ["command-finished"], ["command-finished", "--exit", "1x"],
      ["command-finished", "--exit", "0", "--duration", "soon"],
      ["command-started", "--pid", "abc"],
    ] {
      let output = try await HelperBinary.run(line, environment: environment, stdin: "")
      #expect(output.status == 2, "\(line)")
    }

    #expect(try await listener.linesUpToABarrier().count == 1)
  }
}
