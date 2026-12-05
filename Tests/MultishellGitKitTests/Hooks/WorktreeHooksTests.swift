import Foundation
import MultishellProcess
import TestScratch
import Testing

@testable import MultishellCore
@testable import MultishellGitKit

/// A project's hooks as the coordinator runs them, against real git.
@Suite(.serialized)
struct WorktreeHooksTests {
  /// The shell may print the physical `/private/var` form of the temp
  /// directory, where Foundation says `/var`.
  private func physicalPath(printed text: String) -> String? {
    Scratch.physicalPath(
      of: URL(fileURLWithPath: text.trimmingCharacters(in: .whitespacesAndNewlines))
    )
  }

  @Test func hooksReceiveTheDocumentedEnvironment() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    var project = fixture.project
    project.settings = ProjectSettings(
      postCreateHook:
        "printf \"%s|%s|%s|%s\" \"$MULTISHELL_PROJECT_PATH\" \"$MULTISHELL_PROJECT_NAME\" \"$MULTISHELL_WORKTREE_PATH\" \"$MULTISHELL_BRANCH\" > env.txt"
    )
    let coordinator = fixture.coordinator
    let checkout = try await coordinator.createThenRunPostCreateHook(
      branch: "hooked",
      in: project,
      settings: fixture.worktreeSettings,
    )

    let recorded = try String(
      contentsOf: checkout.appendingPathComponent("env.txt"),
      encoding: .utf8,
    )
    .split(separator: "|").map(String.init)
    #expect(recorded[0] == project.folder.path)
    #expect(recorded[1] == "demo")
    #expect(recorded[2] == checkout.path)
    #expect(recorded[3] == "hooked")
  }

  @Test func everyHookButPreCreateGetsTheWorktreesPort() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    var project = fixture.project
    let record = { (file: String) in
      "printf %s \"${MULTISHELL_PORT-unset}\" > \"$MULTISHELL_PROJECT_PATH/\(file)\""
    }
    project.settings = ProjectSettings(
      preCreateHook: record("pre-create.txt"),
      postCreateHook: record("post-create.txt"),
      preDeleteHook: record("pre-delete.txt"),
      postDeleteHook: record("post-delete.txt"),
    )
    let checkout = try await fixture.coordinator.create(
      branch: "ported",
      in: project,
      settings: fixture.worktreeSettings,
    )
    try await fixture.coordinator.runPostCreateHook(
      for: project,
      worktreePath: checkout,
      branch: "ported",
      port: 41_010,
    )
    let worktree = try await fixture.worktree(onBranch: "ported", in: project)
    try await fixture.coordinator.removeUnlinking(worktree, in: project, port: 41_010)

    let recorded = try ["pre-create", "post-create", "pre-delete", "post-delete"].map { stage in
      try String(
        contentsOf: project.folder.appendingPathComponent("\(stage).txt"),
        encoding: .utf8,
      )
    }
    #expect(recorded == ["unset", "41010", "41010", "41010"])
  }

  @Test func thePostDeleteHookRunsInTheRepositoryWithTheOldPath() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    var project = fixture.project
    project.settings = ProjectSettings(
      postDeleteHook: "printf \"%s|%s\" \"$PWD\" \"$MULTISHELL_WORKTREE_PATH\" > deleted.txt"
    )
    let checkout = try await fixture.coordinator.createThenRunPostCreateHook(
      branch: "bye",
      in: project,
      settings: fixture.worktreeSettings,
    )
    let worktree = try await fixture.worktree(onBranch: "bye", in: project)

    try await fixture.coordinator.removeUnlinking(worktree, in: project)

    let recorded = try String(
      contentsOf: project.folder.appendingPathComponent("deleted.txt"),
      encoding: .utf8,
    )
    .split(separator: "|").map(String.init)
    #expect(URL(fileURLWithPath: recorded[0]).standardizedFileURL.lastPathComponent == "demo")
    #expect(recorded[1] == checkout.path)
  }

  @Test func aHookPastTheTimeoutIsStoppedAndFailsWithTheReason() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    var project = fixture.project
    project.settings = ProjectSettings(preCreateHook: "echo starting\nsleep 30")
    let started = ContinuousClock.now

    let timeout = Duration.seconds(1)
    do {
      try await fixture.coordinator.createThenRunPostCreateHook(
        branch: "slow",
        in: project,
        settings: fixture.worktreeSettings,
        timeout: timeout,
      )
      Issue.record("the hook was not stopped")
    } catch let failure as HookFailure {
      #expect(failure.stage == .preCreate)
      #expect(failure.stopReason == .timedOut(after: timeout))
      #expect((failure.underlying as? ProcessFailure)?.message == "starting")
    }
    #expect(ContinuousClock.now - started < .seconds(10))
    #expect(try await fixture.git.list(project).count == 1, "nothing was created")
  }

  @Test func theStopperEndsAPostCreateHookAndTheFailureSaysTheUserAsked() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let started = fixture.root.appendingPathComponent("started")
    var project = fixture.project
    project.settings = ProjectSettings(postCreateHook: "touch \"\(started.path)\"; sleep 30")
    let stopper = ProcessStopper()
    Task {
      try? await waitUntil { FileManager.default.fileExists(atPath: started.path) }
      stopper.stop()
    }

    do {
      try await fixture.coordinator.createThenRunPostCreateHook(
        branch: "stopped",
        in: project,
        settings: fixture.worktreeSettings,
        stopper: stopper,
      )
      Issue.record("the hook was not stopped")
    } catch let failure as HookFailure {
      #expect(failure.stage == .postCreate && failure.stopReason == .byUser)
    }
    #expect(try await fixture.git.list(project).count == 2, "the worktree exists")
  }

  @Test func aFailingPostCreateHookLeavesTheWorktreeInPlace() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }

    var project = fixture.project
    project.settings = ProjectSettings(postCreateHook: "exit 3")
    let settings = fixture.worktreeSettings

    let coordinator = fixture.coordinator
    await #expect(throws: HookFailure.self) {
      try await coordinator.createThenRunPostCreateHook(
        branch: "doomed",
        in: project,
        settings: settings,
      )
    }
    #expect(try await coordinator.git.list(project).contains { $0.branch == "doomed" })
  }

  @Test func aFailingPreCreateHookLeavesNoWorktreeAndNoBranch() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    var project = fixture.project
    project.settings = ProjectSettings(preCreateHook: "echo refused >&2\nexit 7")

    await #expect(throws: HookFailure.self) {
      try await fixture.coordinator.createThenRunPostCreateHook(
        branch: "refused",
        in: project,
        settings: fixture.worktreeSettings,
      )
    }

    #expect(try await fixture.git.list(project).count == 1)
    #expect(try await fixture.branches() == ["main"], "git was never asked")
    #expect(
      !FileManager.default.fileExists(
        atPath: fixture.worktreeSettings.worktreePath(forBranch: "refused", in: project).path
      )
    )
  }

  @Test func aPreCreateHookRunsInTheRepositoryWithThePlannedPath() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    var project = fixture.project
    project.settings = ProjectSettings(
      preCreateHook: "pwd > pre.txt\nprintf '%s' \"$MULTISHELL_WORKTREE_PATH\" > planned.txt"
    )

    let checkout = try await fixture.coordinator.createThenRunPostCreateHook(
      branch: "planned",
      in: project,
      settings: fixture.worktreeSettings,
    )

    let ran = try String(
      contentsOf: project.folder.appendingPathComponent("pre.txt"),
      encoding: .utf8,
    )
    #expect(
      ran.trimmingCharacters(in: .whitespacesAndNewlines).hasSuffix("/demo"),
      "ran in the repository, not the planned worktree: \(ran)",
    )
    let planned = try String(
      contentsOf: project.folder.appendingPathComponent("planned.txt"),
      encoding: .utf8,
    )
    #expect(planned == checkout.path, "the path the worktree is about to get")
  }

  @Test func aFailingPreDeleteHookLeavesTheWorktree() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    var project = fixture.project
    project.settings = ProjectSettings(preDeleteHook: "exit 1")
    let checkout = try await fixture.coordinator.createThenRunPostCreateHook(
      branch: "kept",
      in: project,
      settings: fixture.worktreeSettings,
    )
    let worktree = try await fixture.worktree(onBranch: "kept", in: project)

    await #expect(throws: HookFailure.self) {
      try await fixture.coordinator.removeUnlinking(worktree, in: project)
    }

    #expect(FileManager.default.fileExists(atPath: checkout.path))
    #expect(try await fixture.git.list(project).count == 2)
  }

  @Test func aPreDeleteHookRunsInTheWorktreeBeforeItGoes() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    var project = fixture.project
    project.settings = ProjectSettings(
      preDeleteHook: "pwd > \"$MULTISHELL_PROJECT_PATH/where.txt\""
    )
    let checkout = try await fixture.coordinator.createThenRunPostCreateHook(
      branch: "leaving",
      in: project,
      settings: fixture.worktreeSettings,
    )
    let worktree = try await fixture.worktree(onBranch: "leaving", in: project)

    try await fixture.coordinator.removeUnlinking(worktree, in: project)

    let ran = try String(
      contentsOf: project.folder.appendingPathComponent("where.txt"),
      encoding: .utf8,
    )
    #expect(physicalPath(printed: ran) == Scratch.physicalPath(of: checkout))
    #expect(!FileManager.default.fileExists(atPath: checkout.path))
  }

  @Test func aPreDeleteHookRunsInTheRepositoryWhenTheDirectoryIsAlreadyGone() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    var project = fixture.project
    project.settings = ProjectSettings(preDeleteHook: "pwd > where.txt")
    let (worktree, _) = try await fixture.worktreeWithItsDirectoryGone()

    try await fixture.coordinator.removeUnlinking(worktree, in: project)

    let ran = try String(
      contentsOf: project.folder.appendingPathComponent("where.txt"),
      encoding: .utf8,
    )
    #expect(physicalPath(printed: ran) == Scratch.physicalPath(of: project.folder))
    #expect(try await fixture.git.list(project).count == 1)
  }

  @Test func aMultiLineHookRunsItsLinesInOrderAndStopsAtAFailure() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    var project = fixture.project
    project.settings = ProjectSettings(
      postCreateHook: "echo one >> order.txt\necho two >> order.txt\nfalse\necho three >> order.txt"
    )

    await #expect(throws: HookFailure.self) {
      try await fixture.coordinator.createThenRunPostCreateHook(
        branch: "lines",
        in: project,
        settings: fixture.worktreeSettings,
      )
    }

    let checkout = fixture.worktreeSettings.worktreePath(forBranch: "lines", in: project)
    let order = try String(
      contentsOf: checkout.appendingPathComponent("order.txt"),
      encoding: .utf8,
    )
    #expect(order == "one\ntwo\n", "in order, in the worktree, and nothing after the failure")
  }

  @Test func hooksRunThroughTheShellTheProjectChose() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let shells = try Scratch.directory("shells")
    defer { Scratch.remove(shells) }
    var project = fixture.project
    project.settings = ProjectSettings(postCreateHook: "true")

    for name in ["zsh", "bash"] {
      let shell = try Scratch.script(
        "printf %s \(name) > shell.txt",
        at: shells.appendingPathComponent(name),
      )
      let created = try await fixture.coordinator.createThenRunPostCreateHook(
        branch: name,
        in: project,
        settings: fixture.worktreeSettings,
        shellPath: shell.path,
      )
      #expect(
        try String(contentsOf: created.appendingPathComponent("shell.txt"), encoding: .utf8)
          == name
      )
    }
  }

  @Test func aHookWithNoShellNamedRunsInTheCoordinatorsFallbackShell() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let shells = try Scratch.directory("shells")
    defer { Scratch.remove(shells) }
    var project = fixture.project
    project.settings = ProjectSettings(postCreateHook: "true")
    let fallback = try Scratch.script(
      "printf fallback > shell.txt",
      at: shells.appendingPathComponent("zsh"),
    )
    let coordinator = WorktreeCoordinator(git: fixture.git, fallbackShellPath: fallback.path)

    let created = try await coordinator.createThenRunPostCreateHook(
      branch: "fallback",
      in: project,
      settings: fixture.worktreeSettings,
    )

    #expect(
      try String(contentsOf: created.appendingPathComponent("shell.txt"), encoding: .utf8)
        == "fallback"
    )
  }
}
