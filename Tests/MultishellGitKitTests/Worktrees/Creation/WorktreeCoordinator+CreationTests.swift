import Foundation
import MultishellProcess
import TestScratch
import TestSupport
import Testing

@testable import MultishellCore
@testable import MultishellGitKit

@Suite(.serialized)
struct WorktreeCoordinatorCreationTests {
  @Test func aCreateBeatenToItsPathByAnotherBranchFailsAndTakesItsBranchBack() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let real = AnyShellQuoting.quote(TestGit.executable.path)
    let mark = AnyShellQuoting.quote(fixture.root.appendingPathComponent("rival-added").path)
    let rivalFirst = try TestGit.runner(
      wrappingRealGitIn: """
        if [ "$1" = worktree ] && [ "$2" = add ] && mkdir \(mark) 2>/dev/null; then
          for word in "$@"; do [ "$previous" = -- ] && target="$word"; previous="$word"; done
          \(real) worktree add -q -b rival "$target" >/dev/null 2>&1
        fi
        """,
      at: fixture.root.appendingPathComponent("fake-git"),
    )

    await #expect(throws: (any Error).self) {
      try await TestGit.coordinator(runner: rivalFirst).createThenRunPostCreateHook(
        branch: "feat",
        in: fixture.project,
        settings: fixture.worktreeSettings,
      )
    }

    #expect(try await fixture.branches() == ["main", "rival"])
  }

  @Test func theCreatedWorktreeIsWhereThePlannedPathSaid() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }

    let planned = fixture.coordinator.plannedPath(
      forBranch: "feat/tabs",
      in: fixture.project,
      settings: fixture.worktreeSettings,
    )
    let created = try await fixture.coordinator.createThenRunPostCreateHook(
      branch: "feat/tabs",
      in: fixture.project,
      settings: fixture.worktreeSettings,
    )

    #expect(created == planned)
    #expect(created.lastPathComponent == "feat-tabs", "slash becomes one directory")
    #expect(try await fixture.branches() == ["feat/tabs", "main"], "the branch keeps its slash")
  }

  @Test func aBaseBranchATagSharesItsNameWithIsStillTheBranch() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let first = try await fixture.head(of: fixture.project.folder)
    try await fixture.commit("second", file: "b.txt", content: "b\n")
    _ = try await fixture.runner.run(["branch", "release", first], in: fixture.project.folder)
    _ = try await fixture.runner.run(["tag", "release"], in: fixture.project.folder)

    let checkout = try await fixture.coordinator.createThenRunPostCreateHook(
      branch: "hotfix",
      in: fixture.project,
      settings: fixture.worktreeSettings,
      basedOn: "release",
    )

    #expect(try await fixture.head(of: checkout) == first)
  }

  @Test func withoutABaseTheNewBranchStartsAtHEAD() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }

    let checkout = try await fixture.coordinator.createThenRunPostCreateHook(
      branch: "x",
      in: fixture.project,
      settings: fixture.worktreeSettings,
    )

    #expect(try await fixture.head(of: checkout) == fixture.head(of: fixture.project.folder))
  }

  @Test func thePrefixIsAppliedAndNeverDoubled() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let settings = WorktreeSettings(worktreeDirectory: "../trees", branchPrefix: "k/")

    let one = try await fixture.coordinator.createThenRunPostCreateHook(
      branch: "one",
      in: fixture.project,
      settings: settings,
    )
    let two = try await fixture.coordinator.createThenRunPostCreateHook(
      branch: "k/two",
      in: fixture.project,
      settings: settings,
    )

    #expect(one.lastPathComponent == "k-one")
    #expect(two.lastPathComponent == "k-two")
    #expect(try await fixture.branches() == ["k/one", "k/two", "main"])
  }

  @Test func thePrefixIsNotAppliedToAnExistingBranch() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    _ = try await fixture.runner.run(["branch", "release"], in: fixture.project.folder)
    let settings = WorktreeSettings(worktreeDirectory: "../trees", branchPrefix: "k/")

    let planned = fixture.coordinator.plannedPath(
      forBranch: "release",
      in: fixture.project,
      settings: settings,
      createsBranch: false,
    )
    let checkout = try await fixture.coordinator.createThenRunPostCreateHook(
      branch: "release",
      in: fixture.project,
      settings: settings,
      createsBranch: false,
    )

    #expect(checkout == planned)
    #expect(checkout.lastPathComponent == "release", "no k- in the directory either")
    let onBranch = try await fixture.runner.run(
      ["rev-parse", "--abbrev-ref", "HEAD"],
      in: checkout,
    )
    #expect(onBranch.trimmingCharacters(in: .whitespacesAndNewlines) == "release")
    #expect(try await fixture.branches() == ["main", "release"], "nothing was created")
  }

  @Test func nestedContainersAreCreatedOnDemand() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let settings = WorktreeSettings(worktreeDirectory: "../deep/er/trees")

    let checkout = try await fixture.coordinator.createThenRunPostCreateHook(
      branch: "n",
      in: fixture.project,
      settings: settings,
    )

    #expect(checkout.path.hasSuffix("/deep/er/trees/n"))
    #expect(
      FileManager.default.fileExists(atPath: checkout.appendingPathComponent("README.md").path)
    )
  }

  @Test func aRefusedCreateLeavesNoContainerDirectory() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let settings = WorktreeSettings(worktreeDirectory: "../deep/er/trees")

    await #expect(throws: ProcessFailure.self) {
      try await fixture.coordinator.createThenRunPostCreateHook(
        branch: "fresh",
        in: fixture.project,
        settings: settings,
        basedOn: "no-such-start",
      )
    }

    let deep = fixture.root.appendingPathComponent("deep", isDirectory: true)
    #expect(
      !FileManager.default.fileExists(atPath: deep.path),
      "git made nothing, so nothing is left",
    )
  }

  @Test func aNewWorktreesIndexIsWrittenAfterTheSecondItsFilesWereCheckedOutIn() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }

    let settling = WorktreeCoordinator(
      git: WorktreeGit(runner: fixture.runner),
      fallbackShellPath: Scratch.startupFreeShellPath,
    )
    let checkout = try await settling.createThenRunPostCreateHook(
      branch: "fresh",
      in: fixture.project,
      settings: fixture.worktreeSettings,
    )

    let index = try await fixture.runner.run(
      ["rev-parse", "--path-format=absolute", "--git-path", "index"],
      in: checkout,
    )
    .trimmingCharacters(in: .whitespacesAndNewlines)
    func second(_ file: String) throws -> Int {
      let date = try #require(
        try FileManager.default.attributesOfItem(atPath: file)[.modificationDate] as? Date
      )
      return Int(date.timeIntervalSince1970.rounded(.down))
    }
    #expect(try second(index) > second(checkout.appendingPathComponent("README.md").path))
  }

  @Test(arguments: ["taken", "taken/below", "parent"])
  func aNewBranchNameAnExistingBranchHoldsIsRefusedBeforeTheHookRuns(
    name: String
  ) async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    _ = try await fixture.runner.run(["branch", "taken"], in: fixture.project.folder)
    _ = try await fixture.runner.run(["branch", "parent/child"], in: fixture.project.folder)
    var project = fixture.project
    project.settings = ProjectSettings(
      preCreateHook: "touch \"$MULTISHELL_PROJECT_PATH/hook-ran\""
    )

    await #expect(throws: BranchNameTaken.self) {
      try await fixture.coordinator.createThenRunPostCreateHook(
        branch: name,
        in: project,
        settings: fixture.worktreeSettings,
      )
    }

    let marker = project.folder.appendingPathComponent("hook-ran")
    #expect(!FileManager.default.fileExists(atPath: marker.path), "the hook did not run")
    #expect(try await fixture.git.list(project).count == 1, "nothing was created")
  }

  @Test(
    .enabled(if: FileManager.default.temporaryDirectory.isOnCaseBlindVolume),
    arguments: ["Taken", "Taken/below", "Parent"],
  )
  func aNameDifferingOnlyInCaseFromABranchIsRefusedBeforeTheHookRunsOnACaseBlindDisk(
    name: String
  ) async throws {
    try await aNewBranchNameAnExistingBranchHoldsIsRefusedBeforeTheHookRuns(name: name)
  }

  /// git runs the repository's `post-checkout` after the checkout and exits with
  /// its status, leaving the worktree made; husky's install step fails there.
  @Test func aFailingPostCheckoutHookStillMakesTheWorktree() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let hooks = fixture.project.folder.appendingPathComponent(".git/hooks")
    try FileManager.default.createDirectory(at: hooks, withIntermediateDirectories: true)
    let hook = hooks.appendingPathComponent("post-checkout")
    try Scratch.script("exit 1", at: hook)

    let checkout = try await fixture.coordinator.createThenRunPostCreateHook(
      branch: "made",
      in: fixture.project,
      settings: fixture.worktreeSettings,
    )

    #expect(try await fixture.git.list(fixture.project).contains { $0.branch == "made" })
    #expect(
      FileManager.default.fileExists(atPath: checkout.appendingPathComponent("README.md").path)
    )
  }

  @Test func anOccupiedTargetDirectoryIsRefusedAndTheHookDoesNotRun() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    var project = fixture.project
    project.settings = ProjectSettings(
      postCreateHook: "touch \"$MULTISHELL_PROJECT_PATH/hook-ran\""
    )
    let target = fixture.worktreeSettings.worktreePath(forBranch: "busy", in: project)
    try FileManager.default.createDirectory(at: target, withIntermediateDirectories: true)
    try "x".write(to: target.appendingPathComponent("file"), atomically: true, encoding: .utf8)

    await #expect(throws: ProcessFailure.self) {
      try await fixture.coordinator.createThenRunPostCreateHook(
        branch: "busy",
        in: project,
        settings: fixture.worktreeSettings,
      )
    }
    #expect(
      !FileManager.default.fileExists(
        atPath: project.folder.appendingPathComponent("hook-ran").path
      )
    )
    #expect(await fixture.git.lacksBranch("busy", in: project), "git made it before refusing")
  }

  @Test func aRefusedCreateKeepsABranchThatWasAlreadyThere() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    _ = try await fixture.runner.run(["branch", "busy"], in: fixture.project.folder)
    let target = fixture.worktreeSettings.worktreePath(forBranch: "busy", in: fixture.project)
    try FileManager.default.createDirectory(at: target, withIntermediateDirectories: true)
    try "x".write(to: target.appendingPathComponent("file"), atomically: true, encoding: .utf8)

    await #expect(throws: ProcessFailure.self) {
      try await fixture.coordinator.createThenRunPostCreateHook(
        branch: "busy",
        in: fixture.project,
        settings: fixture.worktreeSettings,
        createsBranch: false,
      )
    }
    #expect(await !fixture.git.lacksBranch("busy", in: fixture.project))
  }

  /// The sheet cannot send these, Create being off for a name not in the
  /// list; an API caller can, and the hook used to run before git refused.
  @Test func anExistingBranchNameGitWillRefuseRunsNoHook() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    var project = fixture.project
    project.settings = ProjectSettings(
      preCreateHook: "touch \"$MULTISHELL_PROJECT_PATH/hook-ran\""
    )
    let marker = project.folder.appendingPathComponent("hook-ran")

    for name in ["", "  ", "my branch", "HEAD"] {
      await #expect(throws: InvalidBranchName.self, "\(name.debugDescription)") {
        try await fixture.coordinator.createThenRunPostCreateHook(
          branch: name,
          in: project,
          settings: fixture.worktreeSettings,
          createsBranch: false,
        )
      }
      #expect(!FileManager.default.fileExists(atPath: marker.path), "the hook did not run")
    }
    #expect(try await fixture.git.list(project).count == 1, "nothing was created")
  }

  @Test func aBranchCheckedOutElsewhereCannotBeCheckedOutAgain() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }

    // `main` is checked out in the primary worktree already.
    await #expect(throws: ProcessFailure.self) {
      try await fixture.coordinator.createThenRunPostCreateHook(
        branch: "main",
        in: fixture.project,
        settings: fixture.worktreeSettings,
        createsBranch: false,
      )
    }
  }

  @Test func aWorktreeLandsWhereTheSettingsSayOnAPrefixedBranchAndThePostCreateHookRunsInIt()
    async throws
  {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }

    var project = fixture.project
    project.settings = ProjectSettings(postCreateHook: "echo created > hook.txt")
    let settings = WorktreeSettings(worktreeDirectory: "../trees", branchPrefix: "kieran/")

    let coordinator = fixture.coordinator
    let checkout = try await coordinator.createThenRunPostCreateHook(
      branch: "tabs",
      in: project,
      settings: settings,
    )

    #expect(checkout.lastPathComponent == "kieran-tabs")
    #expect(checkout.deletingLastPathComponent().lastPathComponent == "trees")
    #expect(
      FileManager.default.fileExists(atPath: checkout.appendingPathComponent("hook.txt").path)
    )

    let worktrees = try await coordinator.git.list(project)
    #expect(worktrees.count == 2)
    #expect(worktrees.contains { $0.branch == "kieran/tabs" })
  }

  @Test func creationReportsEachStepAndSkipsHooksWithNoScript() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let steps = Recorder<WorktreeCreationStep>()

    try await fixture.coordinator.createThenRunPostCreateHook(
      branch: "plain",
      in: fixture.project,
      settings: fixture.worktreeSettings,
      onStep: { steps.record($0) },
    )
    #expect(steps.received == [.addingWorktree], "no hooks, so no hook steps")

    var hooked = fixture.project
    hooked.settings = ProjectSettings(preCreateHook: "true", postCreateHook: "true")
    steps.clear()
    try await fixture.coordinator.createThenRunPostCreateHook(
      branch: "hooked",
      in: hooked,
      settings: fixture.worktreeSettings,
      onStep: { steps.record($0) },
    )
    #expect(steps.received == [.preCreateHook, .addingWorktree])

    var refused = fixture.project
    refused.settings = ProjectSettings(preCreateHook: "exit 1", postCreateHook: "true")
    steps.clear()
    await #expect(throws: HookFailure.self) {
      try await fixture.coordinator.createThenRunPostCreateHook(
        branch: "refused",
        in: refused,
        settings: fixture.worktreeSettings,
        onStep: { steps.record($0) },
      )
    }
    #expect(steps.received == [.preCreateHook], "nothing past the veto")
  }

  @Test func createStopsBeforeThePostHookWhichRunPostCreateThenRuns() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    var project = fixture.project
    project.settings = ProjectSettings(
      preCreateHook: "echo pre > pre.txt",
      postCreateHook: "echo post > post.txt",
    )

    let checkout = try await fixture.coordinator.create(
      branch: "halves",
      in: project,
      settings: fixture.worktreeSettings,
    )

    #expect(
      FileManager.default.fileExists(atPath: project.folder.appendingPathComponent("pre.txt").path)
    )
    #expect(try await fixture.git.list(project).count == 2, "the worktree exists")
    #expect(
      !FileManager.default.fileExists(atPath: checkout.appendingPathComponent("post.txt").path)
    )

    try await fixture.coordinator.runPostCreateHook(
      for: project,
      worktreePath: checkout,
      branch: "halves",
      port: nil,
    )
    #expect(
      FileManager.default.fileExists(atPath: checkout.appendingPathComponent("post.txt").path)
    )
  }
}
