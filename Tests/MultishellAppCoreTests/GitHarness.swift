import Foundation
import TestScratch
import TestSupport
import Testing

@testable import MultishellAppCore
@testable import MultishellCore
@testable import MultishellGitKit

/// The model on real git in a throwaway repository, with a fake engine and
/// watcher: the sidebar flows from a click to the shells and the repository.
@MainActor
struct GitHarness {
  let root: URL
  let git: GitRunner
  let model: AppModel<FakeSurface>
  let store: WorkspaceStore
  let engine = FakeEngine()
  let watcher = FakeWatcher()
  let platform = FakePlatform()
  let notifier = FakeNotifier()

  var project: Project { model.workspace.projects[0] }

  /// What the watcher holds besides the themes folder, which it always does.
  var watchedRepositoryNames: [String] {
    watcher.watched.filter { $0 != model.themesDirectory }.map(\.lastPathComponent)
  }

  init() async throws {
    git = try TestGit.runner()
    root = Scratch.path("appgit")
    let repository = root.appendingPathComponent("demo", isDirectory: true)
    try await TestRepository.initialise(at: repository, withFirstCommit: true)

    store = WorkspaceStore(
      file: StateFile(fileURL: root.appendingPathComponent("state.json"))
    )
    model = AppModel(
      store: store,
      host: self.engine,
      coordinator: TestGit.coordinator(runner: git),
      watcher: watcher,
      themesDirectory: root.appendingPathComponent("themes", isDirectory: true),
      reviewsDirectory: root.appendingPathComponent("reviews", isDirectory: true),
      dropsDirectory: root.appendingPathComponent("drops", isDirectory: true),
      platform: platform,
      notifier: notifier,
    )
    model.statusReadLog.pace = .unpaced
    model.useScratchLoginEnvironment(home: root)
    // A real run would reach the developer's own agent account.
    model.oneShotRunner.run = { _ in throw HarnessRunsNoAgent() }
    await model.addProject(at: repository)
  }

  /// Waits for the removal that `requestWorktreeRemoval` or a dialog started, up to
  /// ten seconds, by watching the operation entry.
  func awaitOperationEnd(on id: Worktree.ID) async throws {
    try await waitUntil({ model.worktreeOperations[id]?.isRunning != true }, seconds: 10)
    try #require(model.worktreeOperations[id]?.isRunning != true)
  }

  /// `link/key` in the repository, where `link` leads out of it: a list that
  /// passes the spelling check and is refused against the disk.
  func divertARepositoryPathWithASymlink() throws {
    let manager = FileManager.default
    let outside = root.appendingPathComponent("outside", isDirectory: true)
    try manager.createDirectory(at: outside, withIntermediateDirectories: true)
    try "TOP SECRET".write(
      to: outside.appendingPathComponent("key"),
      atomically: true,
      encoding: .utf8,
    )
    try manager.createSymbolicLink(
      at: project.folder.appendingPathComponent("link"),
      withDestinationURL: outside,
    )
  }

  @discardableResult
  func writeSharedSettings(_ json: String) throws -> URL {
    let file = SharedProjectSettings.file(in: project.folder)
    try json.write(to: file, atomically: true, encoding: .utf8)
    return file
  }

  /// Selects the first worktree, which is where the trust question is asked,
  /// and answers it.
  func answerTrust(_ isTrusted: Bool) throws {
    model.select(model.workspace.worktrees(of: project.id)[0])
    model.answerSharedSettingsTrust(
      try #require(model.pendingSharedSettingsTrust),
      isTrusted: isTrusted,
    )
  }

  /// An untracked file, which is what the status badge counts.
  func dirty(_ worktree: Worktree) throws {
    try write("x", to: "dirty.txt", in: worktree)
  }

  func write(_ text: String, to path: String, in worktree: Worktree) throws {
    let url = worktree.folder.appending(path: path)
    try FileManager.default.createDirectory(
      at: url.deletingLastPathComponent(),
      withIntermediateDirectories: true,
    )
    try text.write(to: url, atomically: true, encoding: .utf8)
  }

  /// Every queued status refresh is cancelled and every badge cleared, so a
  /// test sees only the reads it causes. The pace log is left alone.
  func clearStatuses() {
    for pending in model.pendingStatusRefreshes.values { pending.cancel() }
    model.pendingStatusRefreshes = [:]
    model.statuses = [:]
  }

  /// A shell line holding a hook or a fake git until `gate` exists, or until the
  /// harness is torn down.
  func holdLine(until gate: URL) -> String {
    "while [ ! -f \"\(gate.path)\" ] && [ -d \"\(root.path)\" ]; do sleep 0.02; done"
  }

  /// `git worktree add -b` run by hand, as the user would outside the app.
  func addOutsideTheApp(_ branch: String, at directory: URL) async throws {
    try await TestRepository.addWorktree(
      onNewBranch: branch,
      at: directory,
      in: project.folder,
      using: git,
    )
  }

  /// `git worktree remove --force` run by hand, as the user would outside the app.
  func removeOutsideTheApp(_ directory: URL) async throws {
    _ = try await git.run(["worktree", "remove", "--force", directory.path], in: project.folder)
  }

  func branches() async throws -> [String] {
    try await TestRepository.branches(in: project.folder, using: git)
  }

  /// A second repository with one commit, added as a project of its own.
  func addSecondProject() async throws -> Project {
    let second = root.appendingPathComponent("other", isDirectory: true)
    try await TestRepository.initialise(at: second, withFirstCommit: true)
    await model.addProject(at: second)
    return try #require(model.workspace.projects.first { $0.id != project.id })
  }

  /// A new branch from the repository's `HEAD`, as a create with no start point makes.
  func createWorktree(onBranch branch: String) async throws -> Worktree {
    await model.createWorktree(branch: branch, basedOn: nil, createsBranch: true, in: project)
    return try #require(worktree(onBranch: branch))
  }

  func worktree(onBranch branch: String) -> Worktree? {
    model.workspace.worktrees(of: project.id).first { $0.branch == branch }
  }

  /// The autosave debounce would otherwise land 300 ms later and re-make
  /// the directory around its state file.
  func tearDown() {
    model.saveNow()
    Scratch.remove(root)
  }
}
