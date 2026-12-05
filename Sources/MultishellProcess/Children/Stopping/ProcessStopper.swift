import Foundation
import Synchronization

/// A handle to end a running child: SIGHUP then SIGKILL, to the process
/// group. Not SIGTERM, which an interactive bash or zsh ignores.
public final class ProcessStopper: Sendable {
  private struct State {
    var child: RunningChild?
    var pending: ProcessStopReason?
    var applied: ProcessStopReason?
    var appliedTo: RunningChild?
  }

  /// SIGKILL follows for a child that ignores or traps SIGHUP.
  private static let defaultKillGrace: TimeInterval = 3

  private let killGrace: TimeInterval
  private let state = Mutex(State())

  /// The reason this stopper ended the child it was attached to, once it
  /// has; `nil` while the child runs or after it exited on its own.
  var appliedStop: ProcessStopReason? {
    state.withLock { $0.applied }
  }

  /// Whether a stop has been asked for, child or no child: work with no
  /// process to signal reads this to end itself.
  public var isStopRequested: Bool {
    state.withLock { $0.pending != nil || $0.applied != nil }
  }

  public init() {
    killGrace = Self.defaultKillGrace
  }

  init(killGrace: TimeInterval) {
    self.killGrace = killGrace
  }

  /// False for a child already gone. Not Subprocess's teardown, which stops once
  /// the child exits: a grandchild trapping SIGHUP would outlive the shell.
  private static func hangUp(_ child: RunningChild, killingAfter killGrace: TimeInterval) -> Bool {
    let hangupTime = {
      var now = timeval()
      gettimeofday(&now, nil)
      return now
    }()
    let signalled = child.withLivePID { pid in
      // The group where the child leads one, as its own session's leader does;
      // the child alone where the signal says it does not.
      let leadsGroup = kill(-pid, SIGHUP) == 0
      if !leadsGroup { kill(pid, SIGHUP) }
      return (pid: pid, leadsGroup: leadsGroup)
    }
    guard let (pid, leadsGroup) = signalled else { return false }
    ProcessTimerQueue.shared.asyncAfter(deadline: .now() + killGrace) {
      guard leadsGroup else {
        _ = child.withLivePID { kill($0, SIGKILL) }
        return
      }
      // The group, not the shell: a grandchild trapping SIGHUP outlives it.
      // The pid may have been reused by then, so the group is checked first.
      guard ProcessGroup.isStillOurs(hungUpAt: hangupTime, group: pid) else { return }
      kill(-pid, SIGKILL)
    }
    return true
  }

  public func stop() {
    stop(.byUser)
  }

  func stop(_ reason: ProcessStopReason) {
    state.withLock { state in
      // Kept for the next child: a timeout standing here may yet be withdrawn.
      guard state.applied == nil else {
        if case .timedOut = state.applied, reason == .byUser { state.pending = reason }
        return
      }
      guard let child = state.child else {
        state.pending = reason
        return
      }
      // A child already gone was not stopped by this: a timeout dies with the
      // run that armed it, the user's ask carries to the next child.
      guard Self.hangUp(child, killingAfter: killGrace) else {
        if reason == .byUser { state.pending = reason }
        return
      }
      state.applied = reason
      state.appliedTo = child
    }
  }

  /// A timeout whose signal met `child` already on its way out stopped nothing,
  /// so the stopper is left as if it never fired; see Docs/design/architecture.md.
  func withdrawTimeout(from child: RunningChild) {
    state.withLock { state in
      guard case .timedOut = state.applied, state.appliedTo === child else { return }
      state.applied = nil
      state.appliedTo = nil
    }
  }

  /// Called by the runner once the child is running. A stop asked for earlier
  /// was meant for this child, so its run reads as stopped though it exited.
  func attach(_ child: RunningChild) {
    state.withLock { state in
      state.child = child
      guard let pending = state.pending, state.applied == nil else { return }
      _ = Self.hangUp(child, killingAfter: killGrace)
      state.pending = nil
      state.applied = pending
      state.appliedTo = child
    }
  }
}
