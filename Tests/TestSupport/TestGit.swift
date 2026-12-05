import Foundation
import MultishellProcess
import TestScratch

@testable import MultishellGitKit

public enum TestGit {
  /// A commit starts `git maintenance` detached, which wrote a lock into the repository
  /// template while tests copied it, failing the copy.
  private static let automaticMaintenance = "false"

  /// What a fixture's git skips that a throwaway repository never needs: syncing to
  /// disk, auto gc and index threads. About 5% a call, measured.
  private static let fixtureSpeedups = [
    "core.fsync": "none", "gc.auto": "0", "index.threads": "1", "core.preloadIndex": "false",
  ]

  /// Signing is off, or a signing agent asks for the key once per fixture commit, and SSH
  /// is refused, so a remote spelled as GitHub's is never dialled. All ride on the runner.
  public static func runner(
    executable: URL? = nil,
    searchPath: String? = nil,
    loginVariables: [String: String] = [:],
    configuration: [String: String] = [:],
  ) throws -> GitRunner {
    let fixture = [
      "commit.gpgsign": "false", "core.sshCommand": "false",
      "maintenance.auto": automaticMaintenance,
    ].merging(fixtureSpeedups) { kept, _ in kept }
    let merged = fixture.merging(configuration) { _, added in added }
    let variables = ["GIT_CONFIG_NOSYSTEM": "1"].merging(loginVariables) { _, added in added }
    // A search path is what a caller tests, so git is looked up on it.
    if executable == nil, searchPath != nil {
      return try GitRunner(
        searchPath: searchPath,
        loginVariables: variables,
        configuration: merged,
      )
    }
    return try GitRunner(
      executable: executable ?? Self.executable,
      searchPath: searchPath,
      loginVariables: variables,
      configuration: merged,
    )
  }

  /// A runner whose git is a script at `url` running `prelude`, then the real git.
  public static func runner(wrappingRealGitIn prelude: String, at url: URL) throws -> GitRunner {
    let real = AnyShellQuoting.quote(Self.executable.path)
    return try runner(executable: try Scratch.script(prelude + "\nexec \(real) \"$@\"", at: url))
  }

  /// No index settling, which would spend a run of a fake git on every add.
  public static func coordinator(runner: GitRunner) -> WorktreeCoordinator {
    WorktreeCoordinator(
      git: WorktreeGit(runner: runner, settlesNewIndex: false),
      fallbackShellPath: Scratch.startupFreeShellPath,
    )
  }
}
