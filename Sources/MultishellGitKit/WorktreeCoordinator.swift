import Foundation
import MultishellCore

/// What the app calls: git operations plus the project's hooks, with the
/// project's settings deciding branch names and where worktrees live.
public struct WorktreeCoordinator: Sendable {
  /// The reads that are git's answer alone; what stays here adds hooks,
  /// settings or a fan-out.
  public let git: WorktreeGit
  /// The shell a hook runs in where the caller names none: the login shell, or
  /// for a test one that reads no startup files.
  private let fallbackShellPath: String

  init(git: WorktreeGit, fallbackShellPath: String) {
    self.git = git
    self.fallbackShellPath = fallbackShellPath
  }

  /// The git on the process's own PATH, which from the Finder is the system directories
  /// alone; `resolved` replaces it once the login shell's is known.
  public init() throws {
    self.init(
      git: WorktreeGit(runner: try GitRunner()),
      fallbackShellPath: ShellChoice.loginShellPath(),
    )
  }

  /// The git on `searchPath`, the login shell's PATH, past Apple's git shim to the git it
  /// would run. Async, as it may ask xcrun; for the login environment's capture, not launch.
  public static func resolved(
    searchPath: String?,
    replacing previous: Self?,
    loginVariables: [String: String] = [:],
  ) async throws -> Self {
    let executable = await GitExecutable.resolve(
      searchPath: searchPath,
      developerDirectory: await runOnDispatch { GitExecutable.selectedDeveloperDirectory() },
    )
    let runner = try GitRunner(
      executable: executable,
      searchPath: searchPath,
      loginVariables: loginVariables,
      runLog: previous?.git.runLog ?? GitRunLog(),
    )
    // Reads still in flight on the previous git hold slots the new one must count.
    guard let previous else {
      return Self(
        git: WorktreeGit(runner: runner),
        fallbackShellPath: ShellChoice.loginShellPath(),
      )
    }
    return Self(
      git: WorktreeGit(
        runner: runner,
        settlesNewIndex: previous.git.settlesNewIndex,
        readState: previous.git.readState,
      ),
      fallbackShellPath: previous.fallbackShellPath,
    )
  }

  /// The shell a hook runs in: the one the caller named, else the fallback.
  func hookShellPath(_ named: String?) -> String {
    named ?? fallbackShellPath
  }
}
