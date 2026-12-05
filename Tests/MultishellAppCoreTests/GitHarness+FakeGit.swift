import Foundation
import TestSupport

@testable import MultishellAppCore
@testable import MultishellCore

/// Second models on the harness's store with a shell script standing in for git,
/// and the calls that script logged.
extension GitHarness {
  /// A second model on the same store, with `body` as a shell script standing
  /// in for git.
  func modelOnFakeGit(
    _ body: String,
    platform: any Platform = NullPlatform(),
  ) throws -> AppModel<FakeSurface> {
    let fake = try FakeGit.make(body, in: root, loggingCalls: true)
    let model = AppModel(
      store: store,
      host: self.engine,
      coordinator: fake.coordinator,
      watcher: watcher,
      themesDirectory: model.themesDirectory,
      reviewsDirectory: model.reviewsDirectory,
      dropsDirectory: model.dropsDirectory,
      platform: platform,
    )
    model.statusReadLog.pace = .unpaced
    model.useScratchLoginEnvironment(home: root)
    model.presentedError = nil
    return model
  }

  /// A model on fake git whose `git status` takes 0.6 s, read at the standard pace.
  func modelWithSlowStatus() throws -> AppModel<FakeSurface> {
    let fake = try modelOnFakeGit("case \"$*\" in *status*) sleep 0.6;; esac; exit 0")
    fake.statusReadLog.pace = .standard
    return fake
  }

  /// A model on fake git whose first `git status` waits for `gate` to exist.
  func modelWithFirstStatusHeld(until gate: URL) throws -> AppModel<FakeSurface> {
    try modelOnFakeGit(
      """
      case "$*" in
        *status*)
          if mkdir "$SCRATCH/first.claim" 2>/dev/null; then
            touch "$SCRATCH/first"
            \(holdLine(until: gate))
          fi
          printf '## main\\0' ;;
      esac
      """
    )
  }

  /// A model on fake git whose every `git status` waits for `gate`, or for the
  /// harness to be torn down, then answers on `branch`.
  func modelWithStatusHeld(
    until gate: URL,
    answering branch: String,
  ) throws
    -> AppModel<FakeSurface>
  {
    try modelOnFakeGit(
      """
      case "$*" in
        *status*) \(holdLine(until: gate))
          printf '## \(branch)\\0' ;;
      esac
      """
    )
  }

  /// A model on fake git that holds the repository check in `folder` until
  /// `gate` exists, touching `asked` as it starts, and then answers no.
  func modelWithRepositoryCheckHeld(
    in folder: URL,
    until gate: URL,
    asked: URL,
  ) throws
    -> AppModel<FakeSurface>
  {
    try modelOnFakeGit(
      """
      if [ "$*" = "rev-parse --git-dir" ] && [ "$(basename "$PWD")" = "\(folder.lastPathComponent)" ]; then
        touch "\(asked.path)"
        \(holdLine(until: gate))
        exit 1
      fi
      exit 0
      """
    )
  }

  func gitCalls() -> [String] {
    FakeGit.calls(in: root)
  }

  func statusRunCount() -> Int {
    gitCalls().filter { $0.contains("status") }.count
  }

  func gitCallCount(startingWith prefix: String) -> Int {
    gitCalls().filter { $0.hasPrefix(prefix) }.count
  }
}
