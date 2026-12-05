import Foundation
import MultishellCore
import MultishellProcess
import TestScratch
import TestSupport
import Testing

@testable import MultishellGitKit

@Suite
struct GitRunnerTests {
  /// The fixtures turn signing off this way, and a machine that does not sign, CI included,
  /// never notices it breaking, so a plainly visible key is tested against the repo's own.
  @Test func aRunnersConfigurationBeatsTheRepositorysOwn() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let repository = fixture.project.folder
    let git = try TestGit.runner(configuration: ["user.name": "From the runner"])

    try await TestRepository.commit(
      "second",
      files: ["README.md": "second\n"],
      in: repository,
      using: git,
    )

    let author = try await git.run(["log", "-1", "--format=%an"], in: repository)
    #expect(author.trimmingCharacters(in: .whitespacesAndNewlines) == "From the runner")
    // The fixture's own runner passes no name, so the repository's answers.
    let first = try await fixture.runner.run(
      ["log", "-1", "--format=%an", "HEAD~1"],
      in: repository,
    )
    #expect(first.trimmingCharacters(in: .whitespacesAndNewlines) == TestRepository.committerName)
  }

  @Test func aCallsOwnConfigurationBeatsTheRunnersForThatCallAlone() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let git = try TestGit.runner(configuration: ["ms.test": "runner"])

    let asked = try await git.run(
      ["config", "--get", "ms.test"],
      in: fixture.project.folder,
      configuration: ["ms.test": "call"],
    )
    let after = try await git.run(["config", "--get", "ms.test"], in: fixture.project.folder)

    #expect(asked.trimmingCharacters(in: .whitespacesAndNewlines) == "call")
    #expect(after.trimmingCharacters(in: .whitespacesAndNewlines) == "runner")
  }

  @Test func aCallsOwnConfigurationKeepsWhatTheRunnerForcesAndItsSearchPath() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let bin = try Scratch.directory("gitcallpath")
    defer { Scratch.remove(bin) }
    try Scratch.script("printf 'found\\n'", at: bin.appendingPathComponent("ms-call-helper"))
    let git = try TestGit.runner(
      searchPath: bin.path + ":" + (ProcessInfo.processInfo.environment["PATH"] ?? ""),
      configuration: ["alias.helped": "!ms-call-helper"],
    )

    let forced = try await git.run(
      ["config", "--get", "log.showSignature"],
      in: fixture.project.folder,
      configuration: ["ms.test": "call"],
    )
    let helped = try await git.run(
      ["helped"],
      in: fixture.project.folder,
      configuration: ["ms.test": "call"],
    )

    #expect(forced.trimmingCharacters(in: .whitespacesAndNewlines) == "false")
    #expect(helped.contains("found"))
  }

  /// Config of the user's that changes what a read means rather than how it
  /// is worded; see Docs/design/merged-branch.md.
  @Test func everyRunnerSilencesTheConfigThatWouldChangeWhatAReadMeans() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let git = try GitRunner()

    func value(_ key: String) async throws -> String {
      try await git.run(["config", "--get", key], in: fixture.project.folder)
        .trimmingCharacters(in: .whitespacesAndNewlines)
    }
    #expect(try await value("log.showSignature") == "false")
    #expect(try await value("status.showUntrackedFiles") == "normal")

    let asked = try GitRunner(configuration: ["log.showSignature": "true"])
    let overridden = try await asked.run(
      ["config", "--get", "log.showSignature"],
      in: fixture.project.folder,
    )
    #expect(
      overridden.trimmingCharacters(in: .whitespacesAndNewlines) == "true",
      "a caller asking for it still wins",
    )
  }

  /// LFS, a credential helper or a diff driver has git exec a program off PATH, and from the
  /// Finder the app's PATH is the system directories alone.
  @Test func gitsOwnChildrenAreLookedUpOnTheLoginPath() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let bin = try Scratch.directory("gitpath")
    defer { Scratch.remove(bin) }
    try Scratch.script(
      "printf 'found the helper\\n'",
      at: bin.appendingPathComponent("ms-test-helper"),
    )

    // An alias git runs through a shell, which is how a filter or credential
    // helper is reached: it is found only on the PATH the runner carries.
    let git = try TestGit.runner(
      searchPath: bin.path + ":" + (ProcessInfo.processInfo.environment["PATH"] ?? ""),
      configuration: ["alias.helped": "!ms-test-helper"],
    )
    let output = try await git.run(["helped"], in: fixture.project.folder)
    #expect(output.contains("found the helper"))

    let blind = try TestGit.runner(configuration: ["alias.helped": "!ms-test-helper"])
    await #expect(throws: (any Error).self) {
      try await blind.run(["helped"], in: fixture.project.folder)
    }
  }

  /// A worktree holding nothing but untracked work read as clean, so the
  /// badge went over it and the removal dialog offered to trash it.
  @Test func aWorktreeWhoseWorkIsAllUntrackedReadsDirty() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    _ = try await fixture.runner.run(
      ["config", "status.showUntrackedFiles", "no"],
      in: fixture.project.folder,
    )
    try fixture.write("wip\n", to: "scratch.txt")

    let worktree = try await fixture.worktree(onBranch: "main")
    let status = try await WorktreeGit(runner: try GitRunner()).status(of: worktree)

    #expect(status.untracked == 1)
    #expect(status.isDirty, "the repository's own config said not to look")
    #expect(
      status.insertions == 1,
      "and its line is counted, the badge reading from the same list",
    )
  }

  /// From the Finder the process PATH is the system directories alone, so a
  /// git from a version manager is found only on the login shell's.
  @Test func aRunnerGivenOnlyASearchPathRunsTheGitOnIt() async throws {
    let directory = try Scratch.directory("gitsearchpath")
    defer { Scratch.remove(directory) }
    try Scratch.script("echo the searched git", at: directory.appendingPathComponent("git"))
    let other = try Scratch.script(
      "echo the named git",
      at: directory.appendingPathComponent("other-git"),
    )

    let searched = try await GitRunner(searchPath: directory.path).run(
      ["--version"],
      in: directory,
    )
    let named = try await GitRunner(executable: other, searchPath: directory.path)
      .run(["--version"], in: directory)

    #expect(searched.contains("the searched git"))
    #expect(named.contains("the named git"))
    #expect(throws: GitUnavailable.self) {
      _ = try GitRunner(searchPath: directory.appendingPathComponent("empty").path)
    }
  }

  @Test func eachRunAndOutputIsTimedInARecordingLogUnderItsCommandAndDirectory() async throws {
    let directory = try Scratch.directory("gitrunlog")
    defer { Scratch.remove(directory) }
    let git = try Scratch.script("echo ran", at: directory.appendingPathComponent("git"))
    let log = GitRunLog()
    log.setRecording(true)
    let runner = try GitRunner(executable: git, runLog: log)

    _ = try await runner.run(["status", "--porcelain=v2"], in: directory)
    _ = await runner.output(["rev-parse", "HEAD"], in: directory)

    let activity = log.drain()
    #expect(activity.startedCount == 2)
    #expect(activity.runningCount == 0)
    #expect(activity.finishedRuns.map(\.command) == ["git status --porcelain", "git rev-parse"])
    #expect(activity.finishedRuns.allSatisfy { $0.directory == directory })
    #expect(activity.finishedRuns.allSatisfy { ($0.exitUsage?.peakFootprint ?? 0) > 0 })
    #expect(activity.finishedRuns.allSatisfy { ($0.exitUsage?.pid ?? 0) > 0 })
  }

  @Test func aGlobalConfigNamedInTheLoginShellIsTheOneGitReads() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let global = try Scratch.directory("gitloginglobal").appendingPathComponent("config")
    defer { Scratch.remove(global.deletingLastPathComponent()) }
    try "[ms]\n\tprobe = from the login shell\n".write(
      to: global,
      atomically: true,
      encoding: .utf8,
    )
    let git = try TestGit.runner(loginVariables: ["GIT_CONFIG_GLOBAL": global.path])

    let probe = try await git.run(
      ["config", "--global", "--get", "ms.probe"],
      in: fixture.project.folder,
    )

    #expect(probe.trimmingCharacters(in: .whitespacesAndNewlines) == "from the login shell")
  }

  @Test func aLoginShellsRepositoryAndIndexVariablesNeverRedirectGit() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let elsewhere = try Scratch.directory("gitloginelsewhere")
    defer { Scratch.remove(elsewhere) }
    let git = try TestGit.runner(loginVariables: [
      "GIT_DIR": elsewhere.path, "GIT_WORK_TREE": elsewhere.path,
      "GIT_INDEX_FILE": elsewhere.appendingPathComponent("index").path,
    ])

    let top = try await git.run(["rev-parse", "--show-toplevel"], in: fixture.project.folder)
    let tracked = try await git.run(["ls-files"], in: fixture.project.folder)

    #expect(
      URL(fileURLWithPath: top.trimmingCharacters(in: .whitespacesAndNewlines))
        .resolvingSymlinksInPath()
        == fixture.project.folder.resolvingSymlinksInPath()
    )
    #expect(!tracked.isEmpty)
  }

  @Test func aLoginShellsLocaleNeverReachesGitWhoseEnglishMessagesAreMatched() async throws {
    let directory = try Scratch.directory("gitloginlocale")
    defer { Scratch.remove(directory) }
    let git = try Scratch.script(
      #"printf '%s %s %s %s' "${LANG-none}" "${LC_ALL-none}" "${LC_MESSAGES-none}" "${SSH_AUTH_SOCK-none}""#,
      at: directory.appendingPathComponent("git"),
    )
    let runner = try GitRunner(
      executable: git,
      loginVariables: [
        "LANG": "de_DE.UTF-8", "LC_ALL": "de_DE.UTF-8", "LC_MESSAGES": "de_DE.UTF-8",
        "SSH_AUTH_SOCK": "/agent.sock",
      ],
    )

    let seen = try await runner.run(["status"], in: directory).split(separator: " ")

    #expect(seen.last == "/agent.sock")
    #expect(!seen.contains("de_DE.UTF-8"))
  }
}
