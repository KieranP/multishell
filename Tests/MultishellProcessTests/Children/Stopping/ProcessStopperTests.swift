import Foundation
import TestScratch
import Testing

@testable import MultishellProcess

/// The timeout and the user's stop both go through `ProcessStopper`, so both must end an
/// interactive shell, which ignores SIGTERM, and the command it is running.
@Suite
struct ProcessStopperTests {
  /// The app's three seconds made each test that waits out the grace take three.
  private static let shortKillGrace: TimeInterval = 0.3
  private let runner = ProcessRunner()
  private let workingDirectory = URL(fileURLWithPath: NSTemporaryDirectory())

  /// The pid of the `sleep` the shell runs, so the test can check it went
  /// with the shell rather than living on as an orphan.
  private func sleepPID(in output: String) -> pid_t? {
    output.split(whereSeparator: \.isNewline).first.flatMap { Int32($0) }
  }

  /// `kill(pid, 0)` calls a zombie alive and launchd reaps orphans at its own pace, so a
  /// zombie counts as ended and the check waits a little.
  private func hasEnded(_ pid: pid_t, within seconds: Double = 3) async -> Bool {
    let ended = { kill(pid, 0) != 0 || isZombie(pid) }
    try? await waitUntil(ended, seconds: seconds)
    return ended()
  }

  private func isZombie(_ pid: pid_t) -> Bool {
    KernelProcessTable.record(of: pid).map { Int32($0.kp_proc.p_stat) == SZOMB } ?? false
  }

  private func spawnExitingChild() throws -> pid_t {
    var pid: pid_t = 0
    let argv: [UnsafeMutablePointer<CChar>?] = [strdup("/usr/bin/true"), nil]
    defer { for argument in argv { free(argument) } }
    try #require(posix_spawn(&pid, "/usr/bin/true", nil, nil, argv, environ) == 0)
    return pid
  }

  @Test func aStopReachingAnExitedChildNotYetMarkedSignalsNothing() throws {
    let pid = try spawnExitingChild()
    var info = siginfo_t()
    waitid(P_PID, id_t(pid), &info, WEXITED | WNOWAIT)
    defer { waitpid(pid, nil, 0) }
    let child = RunningChild()
    child.markStarted(pid)
    let stopper = ProcessStopper()
    stopper.attach(child)

    stopper.stop(.timedOut(after: .milliseconds(1)))
    #expect(stopper.appliedStop == nil)
    #expect(!child.isRunning)
  }

  @Test func aStopReachingAReapedChildNotYetMarkedSignalsNothing() {
    let child = RunningChild()
    child.markStarted(deadPID())
    let stopper = ProcessStopper()
    stopper.attach(child)

    stopper.stop()
    #expect(stopper.appliedStop == nil)
    #expect(!child.isRunning)
  }

  @Test func aStopAskedBeforeAChildThatExitedFirstIsAttachedStopsThatRun() throws {
    let pid = try spawnExitingChild()
    var info = siginfo_t()
    waitid(P_PID, id_t(pid), &info, WEXITED | WNOWAIT)
    defer { waitpid(pid, nil, 0) }
    let child = RunningChild()
    child.markStarted(pid)
    let stopper = ProcessStopper()
    stopper.stop()

    stopper.attach(child)

    #expect(stopper.appliedStop == .byUser)
  }

  @Test func aTimeoutEndsAnInteractiveShellAndTheCommandItRuns() async throws {
    for shell in InstalledShells.only(["/bin/zsh", "/bin/bash"]) {
      let started = ContinuousClock.now
      let output = try await runner.capture(
        URL(fileURLWithPath: shell),
        ["-i", "-c", "sleep 30 & echo $!; wait"],
        in: workingDirectory,
        environment: [
          "HOME": workingDirectory.path, "ZDOTDIR": workingDirectory.path, "HISTFILE": "",
        ],
        timeout: .milliseconds(500),
      )
      let elapsed = ContinuousClock.now - started
      #expect(output.stopReason == .timedOut(after: .milliseconds(500)), "\(shell)")
      #expect(!output.succeeded, "\(shell)")
      // The child sleeps thirty, so twelve tells a stop from no stop
      // rather than a fast runner from a slow one.
      #expect(elapsed < .seconds(12), "\(shell) took \(elapsed) to be ended")
      let child = try #require(sleepPID(in: output.standardOutput), "\(shell)")
      #expect(await hasEnded(child), "\(shell) left its sleep running as pid \(child)")
    }
  }

  @Test func theStopperEndsTheChildAndSaysTheUserAsked() async throws {
    let scratch = try Scratch.directory("stopped-child")
    defer { Scratch.remove(scratch) }
    let ready = scratch.appendingPathComponent("ready")
    let stopper = ProcessStopper()
    Task {
      try? await waitUntil { FileManager.default.fileExists(atPath: ready.path) }
      stopper.stop()
    }
    let started = ContinuousClock.now
    let output = try await runner.capture(
      URL(fileURLWithPath: "/bin/sh"),
      ["-c", "touch \"\(ready.path)\"; sleep 30"],
      in: workingDirectory,
      stopper: stopper,
    )
    #expect(output.stopReason == .byUser)
    #expect(FileManager.default.fileExists(atPath: ready.path), "stopped while it ran, not before")
    #expect(ContinuousClock.now - started < .seconds(12), "the child sleeps thirty")
  }

  @Test func aStopAskedBeforeTheChildStartsAppliesToIt() async throws {
    let stopper = ProcessStopper()
    stopper.stop()
    let output = try await runner.capture(
      URL(fileURLWithPath: "/bin/sh"),
      ["-c", "sleep 30"],
      in: workingDirectory,
      stopper: stopper,
    )
    #expect(output.stopReason == .byUser)
    #expect(!output.succeeded, "hung up, not slept out")
  }

  /// The status proves the kill, not a clock: a loaded CI runner's startup
  /// stall alone ran past a 12s bound.
  @Test func aChildThatIgnoresSIGHUPIsKilledAfterTheGrace() async throws {
    let started = ContinuousClock.now
    let output = try await runner.capture(
      URL(fileURLWithPath: "/bin/sh"),
      ["-c", "trap '' HUP; sleep 30"],
      in: workingDirectory,
      timeout: .milliseconds(200),
      stopper: ProcessStopper(killGrace: Self.shortKillGrace),
    )
    let elapsed = ContinuousClock.now - started
    #expect(output.stopReason == .timedOut(after: .milliseconds(200)))
    #expect(elapsed >= .seconds(Self.shortKillGrace), "the grace was skipped: \(elapsed)")
    #expect(output.status == 128 + SIGKILL, "the kill never came: exit status \(output.status)")
  }

  @Test func aChildThatFinishesInTimeHasNoStop() async throws {
    let stopper = ProcessStopper()
    let output = try await runner.capture(
      URL(fileURLWithPath: "/bin/sh"),
      ["-c", "printf ok"],
      in: workingDirectory,
      timeout: .seconds(5),
      stopper: stopper,
    )
    #expect(output.stopReason == nil && output.succeeded)
    #expect(stopper.appliedStop == nil)
  }

  /// `WorktreeCoordinator.remove` gives one stopper to both delete hooks; a Cancel between
  /// them used to leave the second running unsignalled while the run read as stopped.
  @Test func aStopBetweenTwoChildrenCarriesToTheSecondRatherThanPoisoning() async throws {
    let stopper = ProcessStopper()
    let first = try await runner.capture(
      URL(fileURLWithPath: "/bin/sh"),
      ["-c", "printf ok"],
      in: workingDirectory,
      stopper: stopper,
    )
    #expect(first.succeeded)

    stopper.stop()
    #expect(
      stopper.appliedStop == nil,
      "nothing was signalled: the first child had already exited",
    )
    #expect(stopper.isStopRequested, "but the ask stands for whatever runs next")

    let started = ContinuousClock.now
    let second = try await runner.capture(
      URL(fileURLWithPath: "/bin/sh"),
      ["-c", "sleep 30"],
      in: workingDirectory,
      stopper: stopper,
    )
    #expect(second.stopReason == .byUser, "the second hook is the one the Cancel was for")
    #expect(ContinuousClock.now - started < .seconds(12), "it slept its thirty")
  }

  /// The timer is armed per child, so a timeout firing as its child exits must not carry
  /// on and end the next hook, a live child nobody asked to stop.
  @Test func aTimeoutThatMissesItsChildDoesNotEndTheNextOne() async throws {
    let stopper = ProcessStopper()
    let first = try await runner.capture(
      URL(fileURLWithPath: "/bin/sh"),
      ["-c", "printf ok"],
      in: workingDirectory,
      stopper: stopper,
    )
    #expect(first.succeeded)

    // The race, run outright: the child is gone, and its timer fires anyway.
    stopper.stop(.timedOut(after: .milliseconds(1)))
    #expect(stopper.appliedStop == nil)
    #expect(!stopper.isStopRequested, "a timeout dies with the run that armed it")

    let second = try await runner.capture(
      URL(fileURLWithPath: "/bin/sh"),
      ["-c", "printf two"],
      in: workingDirectory,
      stopper: stopper,
    )
    #expect(second.stopReason == nil && second.standardOutput == "two")
  }

  /// A child with SIGHUP blocked takes the timeout's signal as one already exiting
  /// does: it arrives and changes nothing. The child says when it has blocked it.
  private func startChildBlockingSIGHUP(
    stopper: ProcessStopper,
    in scratch: URL,
  ) -> Task<ProcessOutput, any Error> {
    let ready = scratch.appendingPathComponent("ready").path
    let goFile = scratch.appendingPathComponent("go").path
    let script =
      "sigprocmask(SIG_BLOCK, POSIX::SigSet->new(SIGHUP)); open(my $f, '>', '\(ready)');"
      + " close($f); select(undef, undef, undef, 0.02) until -e '\(goFile)'; exit 0"
    return Task {
      try await runner.capture(
        URL(fileURLWithPath: "/usr/bin/perl"),
        ["-MPOSIX", "-e", script],
        in: workingDirectory,
        stopper: stopper,
      )
    }
  }

  @Test func aChildThatExitsCleanlyAsItsTimeoutFiresIsNotReportedAsTimedOut() async throws {
    let scratch = try Scratch.directory("timeout-race")
    defer { Scratch.remove(scratch) }
    let stopper = ProcessStopper()
    let run = startChildBlockingSIGHUP(stopper: stopper, in: scratch)
    try await waitUntil {
      FileManager.default.fileExists(atPath: scratch.appendingPathComponent("ready").path)
    }

    stopper.stop(.timedOut(after: .milliseconds(1)))
    #expect(stopper.appliedStop != nil, "the signal was sent")
    try Data().write(to: scratch.appendingPathComponent("go"))
    let output = try await run.value

    #expect(output.stopReason == nil && output.succeeded)
    #expect(!stopper.isStopRequested, "the stage it belongs to carries on with it")
  }

  @Test func aCancelWhileAWithdrawnTimeoutStoodCarriesToTheNextChild() async throws {
    let scratch = try Scratch.directory("timeout-race-cancel")
    defer { Scratch.remove(scratch) }
    let stopper = ProcessStopper()
    let run = startChildBlockingSIGHUP(stopper: stopper, in: scratch)
    let ready = scratch.appendingPathComponent("ready").path
    try await waitUntil { FileManager.default.fileExists(atPath: ready) }
    try #require(FileManager.default.fileExists(atPath: ready))
    stopper.stop(.timedOut(after: .milliseconds(1)))

    stopper.stop()
    try Data().write(to: scratch.appendingPathComponent("go"))
    _ = try await run.value

    #expect(stopper.isStopRequested)
    let next = try await runner.capture(
      URL(fileURLWithPath: "/bin/sh"),
      ["-c", "sleep 30"],
      in: workingDirectory,
      stopper: stopper,
    )
    #expect(next.stopReason == .byUser)
    #expect(!next.succeeded, "hung up, not slept out")
  }

  /// SIGHUP reaches the group, so the shell goes at once and the guard on it
  /// let a grandchild that traps SIGHUP run until the user logged out.
  @Test func aGrandchildThatTrapsSIGHUPIsKilledThoughTheShellWentAtOnce() async throws {
    let output = try await runner.capture(
      URL(fileURLWithPath: "/bin/sh"),
      ["-c", "/bin/sh -c \"trap '' HUP; sleep 30\" & echo $!; wait"],
      in: workingDirectory,
      timeout: .milliseconds(200),
      stopper: ProcessStopper(killGrace: Self.shortKillGrace),
    )
    let child = try #require(sleepPID(in: output.standardOutput))
    #expect(await hasEnded(child), "left running as pid \(child)")
  }

  /// Every member left is younger than the hangup, as a stranger's group is,
  /// but the group's leader is gone rather than young.
  @Test func aChildTheHangupItselfStartedIsKilledAfterTheGrace() async throws {
    let output = try await runner.capture(
      URL(fileURLWithPath: "/bin/sh"),
      [
        "-c",
        "trap 'sleep 30 </dev/null >/dev/null 2>&1 & echo $!; exit 0' HUP; "
          + "while :; do sleep 0.05; done",
      ],
      in: workingDirectory,
      timeout: .milliseconds(200),
      stopper: ProcessStopper(killGrace: Self.shortKillGrace),
    )
    let child = try #require(sleepPID(in: output.standardOutput))
    #expect(
      await hasEnded(child, within: Self.shortKillGrace + 5),
      "left running as pid \(child)",
    )
  }
}
