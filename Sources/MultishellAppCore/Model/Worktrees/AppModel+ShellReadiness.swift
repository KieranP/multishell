import Foundation
import MultishellCore

extension AppModel {
  /// The worktree in view when a shell may start in it. `nil` otherwise,
  /// the missing-directory alert already raised.
  func requireWorktreeForShell() -> Worktree? {
    worktreeInView.flatMap { requireShellReady($0) ? $0 : nil }
  }

  /// Whether a shell may start in `worktree`: no create or remove running or
  /// failed there, and its directory present. Every way of starting one asks.
  func requireShellReady(_ worktree: Worktree) -> Bool {
    isShellReadyBesidesDirectory(worktree) && requireDirectory(of: worktree)
  }

  /// The rest of that rule, for a caller whose select has just probed the directory.
  func isShellReadyBesidesDirectory(_ worktree: Worktree) -> Bool {
    !isBusy(worktree.id)
  }

  /// Checked before anything that starts a shell, a missing directory being
  /// refused. Named for the demand, since it raises the alert itself.
  func requireDirectory(of worktree: Worktree) -> Bool {
    switch directoryProbe.probe(worktree.folder.path) {
    case .present:
      noteDirectoryPresent(of: worktree.id)
      return true

    case .missing: presentedError = .worktreeDirectoryMissing(worktree.folder.path)
    case .unanswered: presentedError = .worktreeDirectoryUnanswered(worktree.folder.path)
    }
    return false
  }
}
