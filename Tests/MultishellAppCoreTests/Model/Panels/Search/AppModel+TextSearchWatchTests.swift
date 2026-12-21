import Foundation
import MultishellCore
import TestScratch
import Testing

@testable import MultishellAppCore
@testable import MultishellGitKit

@Suite(.serialized) @MainActor
struct AppModelTextSearchWatchTests {
  @Test func aFileChangedWhileThePageShowsIsSearchedAgain() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    try harness.write("marker\n", to: "b.txt", in: main)

    await harness.model.noteTextSearchChanges(
      harness.model.fileChangeTargets([main.folder.appending(path: "b.txt")])
    )

    try await waitUntil {
      harness.model.textSearchState(of: main.id).results?.files.map(\.path) == ["a.txt", "b.txt"]
    }
    #expect(harness.model.textSearchState(of: main.id).results?.files.count == 2)
  }

  @Test func aChangeInsideASubmoduleSearchesNothingAgain() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try harness.write("[submodule \"lib\"]\n\tpath = vendor/lib\n", to: ".gitmodules", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    try harness.write("marker\n", to: "vendor/lib/b.txt", in: main)

    await harness.model.noteTextSearchChanges(
      harness.model.fileChangeTargets([main.folder.appending(path: "vendor/lib/b.txt")])
    )

    #expect(harness.model.pendingTextSearches[main.id] == nil)
    #expect(!harness.model.staleTextSearches.contains(main.id))
  }

  @Test func aChangeInsideANestedRepositorySearchesNothingAgain() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try harness.write("ref: refs/heads/main\n", to: "tools/lib/.git/HEAD", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    try harness.write("marker\n", to: "tools/lib/out/b.txt", in: main)

    await harness.model.noteTextSearchChanges(
      harness.model.fileChangeTargets([main.folder.appending(path: "tools/lib/out/b.txt")])
    )

    #expect(harness.model.pendingTextSearches[main.id] == nil)
    #expect(!harness.model.staleTextSearches.contains(main.id))
  }

  @Test func anEventOnANestedRepositorysTopFolderSearchesNothingAgain() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    try harness.write("ref: refs/heads/main\n", to: "tools/lib/.git/HEAD", in: main)

    await harness.model.noteTextSearchChanges(
      harness.model.fileChangeTargets([main.folder.appending(path: "tools/lib")])
    )

    #expect(harness.model.pendingTextSearches[main.id] == nil)
    #expect(!harness.model.staleTextSearches.contains(main.id))
  }

  @Test func aChangeGitIgnoresSearchesNothingAgain() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("built/\n", to: ".gitignore", in: main)
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    try harness.write("marker\n", to: "built/out.txt", in: main)

    await harness.model.noteTextSearchChanges(
      harness.model.fileChangeTargets([main.folder.appending(path: "built/out.txt")])
    )

    #expect(harness.model.pendingTextSearches[main.id] == nil)
  }

  @Test func aChangeGitIgnoresBesideAMoveOfGitsOwnSearchesNothingAgain() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("built/\n", to: ".gitignore", in: main)
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    try harness.write("marker\n", to: "built/out.txt", in: main)

    await harness.model.noteTextSearchChanges(
      harness.model.fileChangeTargets([
        main.folder.appending(path: ".git/index"), main.folder.appending(path: "built/out.txt"),
      ])
    )

    #expect(harness.model.pendingTextSearches[main.id] == nil)
  }

  @Test func aFileForcedInUnderAnIgnoredFolderIsSearchedAgain() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("built/\n", to: ".gitignore", in: main)
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    try harness.write("x\n", to: "built/out.txt", in: main)
    await harness.model.noteFileChanges([main.folder.appending(path: "built/out.txt")])
    #expect(harness.model.pendingTextSearches[main.id] == nil)
    try harness.write("marker\n", to: "built/out.txt", in: main)
    _ = try await harness.git.run(["add", "-f", "built/out.txt"], in: main.folder)

    await harness.model.noteFileChanges([
      main.folder.appending(path: ".git/index"), main.folder.appending(path: "built/out.txt"),
    ])

    try await waitUntil {
      harness.model.textSearchState(of: main.id).results?.files.map(\.path)
        == ["a.txt", "built/out.txt"]
    }
    #expect(harness.model.textSearchState(of: main.id).results?.files.count == 2)
  }

  @Test func aFileSkippedAsIgnoredThatGitThenTracksIsSearchedAgain() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("built/\n", to: ".gitignore", in: main)
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    try harness.write("marker\n", to: "built/gen.txt", in: main)
    await harness.model.noteFileChanges([main.folder.appending(path: "built/gen.txt")])
    #expect(harness.model.pendingTextSearches[main.id] == nil)
    _ = try await harness.git.run(["add", "-f", "built/gen.txt"], in: main.folder)

    await harness.model.noteFileChanges([main.folder.appending(path: ".git/index")])

    try await waitUntil {
      harness.model.textSearchState(of: main.id).results?.files.map(\.path)
        == ["a.txt", "built/gen.txt"]
    }
    #expect(harness.model.textSearchState(of: main.id).results?.files.count == 2)
  }

  @Test func aFileSkippedAsIgnoredStillIgnoredWhenGitMovesSearchesNothingAgain() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("built/\n", to: ".gitignore", in: main)
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    try harness.write("marker\n", to: "built/gen.txt", in: main)
    await harness.model.noteFileChanges([main.folder.appending(path: "built/gen.txt")])

    await harness.model.noteFileChanges([main.folder.appending(path: ".git/index")])

    #expect(harness.model.pendingTextSearches[main.id] == nil)
  }

  @Test func changesLetPassAsIgnoredAreKeptByTheFolderGitIgnores() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("built/\n*.log\n", to: ".gitignore", in: main)
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    try harness.write("x\n", to: "built/a.txt", in: main)
    try harness.write("x\n", to: "built/deep/b.txt", in: main)
    try harness.write("x\n", to: "run.log", in: main)

    await harness.model.noteFileChanges(
      ["built/a.txt", "built/deep/b.txt", "run.log"].map { main.folder.appending(path: $0) }
    )

    #expect(harness.model.ignoredChangesSinceTextSearch[main.id] == ["built", "run.log"])
  }

  @Test func aKeptFolderSinceDeletedSearchesNothingAgainWhenGitMoves() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("built/\n", to: ".gitignore", in: main)
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    try harness.write("x\n", to: "built/a.txt", in: main)
    await harness.model.noteFileChanges([main.folder.appending(path: "built/a.txt")])
    try FileManager.default.removeItem(at: main.folder.appending(path: "built"))
    await harness.model.noteFileChanges([main.folder.appending(path: "built/a.txt")])

    await harness.model.noteFileChanges([main.folder.appending(path: ".git/index")])

    #expect(harness.model.pendingTextSearches[main.id] == nil)
  }

  @Test func deletedFilesGitIgnoresAreDroppedWhenGitMoves() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("built/\n", to: ".gitignore", in: main)
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    let deleted = ["built/a.txt", "built/b.txt"].map { main.folder.appending(path: $0) }
    await harness.model.noteFileChanges(deleted)

    await harness.model.noteFileChanges([main.folder.appending(path: ".git/index")])

    #expect(harness.model.ignoredChangesSinceTextSearch[main.id]?.isEmpty ?? true)
    #expect(harness.model.pendingTextSearches[main.id] == nil)
  }

  @Test func aChangeWeighedWhileANewQueryWasTypedLeavesItsSearchAlone() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    let asked = harness.root.appending(path: "asked")
    let gate = harness.root.appending(path: "go")
    let held = try harness.modelOnFakeGit(
      """
      case "$*" in
        *check-ignore*)
          touch "\(asked.path)"
          \(harness.holdLine(until: gate))
          exit 1 ;;
      esac
      """
    )
    held.updateTextSearch(of: main.id) { $0.query = TextSearchQuery(text: "foo") }
    try harness.write("foo\n", to: "a.txt", in: main)
    let targets = held.fileChangeTargets([main.folder.appending(path: "a.txt")])

    let round = Task { await held.noteTextSearchChanges(targets) }
    try await waitUntil { FileManager.default.fileExists(atPath: asked.path) }
    try #require(FileManager.default.fileExists(atPath: asked.path))
    held.setTextSearchQuery(TextSearchQuery(text: "foob"), in: main.id)
    try Data().write(to: gate)
    await round.value

    #expect(!held.staleTextSearches.contains(main.id))
    #expect(!held.textSearchesAskedAgain.contains(main.id))
  }

  @Test func anIgnoredChangeWeighedWhileARerunBeganIsNotKeptAsUnread() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    let asked = harness.root.appending(path: "asked")
    let gate = harness.root.appending(path: "go")
    let held = try harness.modelOnFakeGit(
      """
      case "$*" in
        *check-ignore*)
          touch "\(asked.path)"
          \(harness.holdLine(until: gate))
          echo ./built/a.txt
          exit 0 ;;
      esac
      """
    )
    held.updateTextSearch(of: main.id) { $0.query = TextSearchQuery(text: "foo") }
    try harness.write("x\n", to: "built/a.txt", in: main)
    let targets = held.fileChangeTargets([main.folder.appending(path: "built/a.txt")])

    let round = Task { await held.noteTextSearchChanges(targets) }
    try await waitUntil { FileManager.default.fileExists(atPath: asked.path) }
    try #require(FileManager.default.fileExists(atPath: asked.path))
    held.scheduleTextSearch(of: main.id, after: .zero, keepingResultsUntilDone: true)
    try Data().write(to: gate)
    await round.value

    #expect(held.ignoredChangesSinceTextSearch[main.id] == nil)
  }

  @Test func theSearchsIgnoreCheckHoldsNoStatusRead() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    let asked = harness.root.appending(path: "asked")
    let gate = harness.root.appending(path: "go")
    let held = try harness.modelOnFakeGit(
      """
      case "$*" in
        *check-ignore*)
          touch "\(asked.path)"
          \(harness.holdLine(until: gate))
          exit 1 ;;
      esac
      """
    )
    held.commonGitDirectories = harness.model.commonGitDirectories
    held.updateTextSearch(of: main.id) { $0.query = TextSearchQuery(text: "foo") }
    try harness.write("foo\n", to: "a.txt", in: main)

    let round = Task {
      await held.noteFileChanges([
        main.folder.appending(path: "a.txt"), main.folder.appending(path: ".git/index"),
      ])
    }
    try await waitUntil { FileManager.default.fileExists(atPath: asked.path) }
    try #require(FileManager.default.fileExists(atPath: asked.path))

    #expect(held.pendingStatusRefreshes[main.id] != nil || harness.statusRunCount() > 0)
    try Data().write(to: gate)
    await round.value
  }

  @Test func batchesArrivingWhileTheSearchAsksGitWaitForOneMoreRunBetweenThem() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    let gate = harness.root.appending(path: "go")
    let held = try harness.modelOnFakeGit(
      """
      case "$*" in *check-ignore*) \(harness.holdLine(until: gate)) ;; esac
      for asked; do case "$asked" in ./*) echo "$asked" ;; esac; done
      """
    )
    held.updateTextSearch(of: main.id) { $0.query = TextSearchQuery(text: "foo") }
    let ignoreChecks = { harness.gitCalls().filter { $0.contains("check-ignore") } }
    let note = { (path: String) in
      await held.noteTextSearchChanges(
        held.fileChangeTargets([main.folder.appending(path: path)])
      )
    }
    let first = Task { await note("first") }
    try await waitUntil { ignoreChecks().count == 1 }

    var returned = 0
    let later = (0..<20).map { index in
      Task {
        await note("later-\(index)")
        returned += 1
      }
    }
    try await waitUntil { returned == later.count || ignoreChecks().count > later.count }
    try Data().write(to: gate)
    await first.value
    for batch in later { await batch.value }

    #expect(ignoreChecks().count == 2)
    #expect(held.ignoredChangesSinceTextSearch[main.id]?.count == 21)
  }

  @Test func aListedFileRemovedFromAFolderGitIgnoresIsSearchedAgain() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("built/\n", to: ".gitignore", in: main)
    try harness.write("x\n", to: "built/other.o", in: main)
    try harness.write("marker\n", to: "built/x.js", in: main)
    _ = try await harness.git.run(["add", "-f", "built/x.js"], in: main.folder)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    try #require(harness.model.textSearchState(of: main.id).results?.files.count == 1)
    _ = try await harness.git.run(["rm", "-qf", "built/x.js"], in: main.folder)

    await harness.model.noteFileChanges([
      main.folder.appending(path: "built/x.js"), main.folder.appending(path: ".git/index"),
    ])

    try await waitUntil { harness.model.textSearchState(of: main.id).results?.files == [] }
    #expect(harness.model.textSearchState(of: main.id).results?.files == [])
  }

  @Test func deletingAGitignoreSearchesWhatItHid() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("secret.txt\n", to: ".gitignore", in: main)
    try harness.write("marker\n", to: "a.txt", in: main)
    try harness.write("marker\n", to: "secret.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    try FileManager.default.removeItem(at: main.folder.appending(path: ".gitignore"))

    await harness.model.noteFileChanges([main.folder.appending(path: ".gitignore")])

    try await waitUntil {
      harness.model.textSearchState(of: main.id).results?.files.map(\.path)
        == ["a.txt", "secret.txt"]
    }
    #expect(harness.model.textSearchState(of: main.id).results?.files.count == 2)
  }

  @Test func aFileDeletedWhileASearchRunsSearchesAgainAfterIt() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let gate = harness.root.appending(path: "first-gate")
    let laterGate = harness.root.appending(path: "later-gate")
    let (model, main) = try harness.modelOnHeldSearch(until: gate, laterUntil: laterGate)
    model.setTextSearchQuery(TextSearchQuery(text: "marker"), in: main.id)
    try Data().write(to: gate)
    try await waitUntil { !model.textSearchState(of: main.id).isSearching }
    model.rerunTextSearch(of: main.id)

    await model.noteTextSearchChanges(
      model.fileChangeTargets([main.folder.appending(path: "c.txt")])
    )

    #expect(model.textSearchesAskedAgain.contains(main.id))
    try Data().write(to: laterGate)
  }

  @Test func aWorktreeRemovedWhileGitWeighedItsChangesKeepsNoneOfThem() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let path = harness.root.appending(path: "demo-gone", directoryHint: .isDirectory)
    try await harness.addOutsideTheApp("gone", at: path)
    await harness.model.refreshWorktrees(of: harness.project)
    let doomed = try #require(harness.worktree(onBranch: "gone"))
    let main = try #require(harness.worktree(onBranch: "main"))
    let asked = harness.root.appending(path: "asked")
    let gate = harness.root.appending(path: "go")
    let held = try harness.modelOnFakeGit(
      """
      case "$*" in
        *check-ignore*)
          touch "\(asked.path)"
          \(harness.holdLine(until: gate))
          exit 1 ;;
      esac
      """
    )
    held.updateTextSearch(of: doomed.id) { $0.query = TextSearchQuery(text: "marker") }
    try harness.write("marker\n", to: "built/out.txt", in: doomed)
    let targets = held.fileChangeTargets([doomed.folder.appending(path: "built/out.txt")])

    let round = Task { await held.noteTextSearchChanges(targets) }
    try await waitUntil { FileManager.default.fileExists(atPath: asked.path) }
    try #require(FileManager.default.fileExists(atPath: asked.path))
    harness.store.replaceWorktrees([main], forProject: harness.project.id)
    held.forgetWorktrees([doomed.id])
    try Data().write(to: gate)
    await round.value

    #expect(held.ignoredChangesSinceTextSearch[doomed.id] == nil)
  }

  @Test func showingThePageAgainWithNothingChangedSearchesNothing() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    harness.model.setShowsFilesPanel(false)

    harness.model.setShowsFilesPanel(true)

    #expect(harness.model.pendingTextSearches[main.id] == nil)
  }

  @Test func aFileChangedWhileThePageIsAwayIsSearchedOnItsReturn() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    harness.model.setFilesPanelMode(.files)
    try harness.write("marker\n", to: "b.txt", in: main)
    await harness.model.noteTextSearchChanges(
      harness.model.fileChangeTargets([main.folder.appending(path: "b.txt")])
    )
    #expect(harness.model.pendingTextSearches[main.id] == nil, "nothing searched while away")

    harness.model.setFilesPanelMode(.search)

    try await waitUntil {
      harness.model.textSearchState(of: main.id).results?.files.map(\.path) == ["a.txt", "b.txt"]
    }
  }

  @Test func aFileChangedUnderACoveredWindowSearchesNothingYet() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    harness.platform.isWorkspaceWindowVisible = false

    await harness.model.noteTextSearchChanges(
      harness.model.fileChangeTargets([main.folder.appending(path: "a.txt")])
    )

    #expect(harness.model.pendingTextSearches[main.id] == nil)
    #expect(harness.model.staleTextSearches.contains(main.id))
  }

  @Test func aStaleSearchsPageOpenedUnderACoveredWindowSearchesNothingYet() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    harness.model.setShowsFilesPanel(false)
    await harness.model.noteTextSearchChanges(
      harness.model.fileChangeTargets([main.folder.appending(path: "a.txt")])
    )
    harness.platform.isWorkspaceWindowVisible = false

    harness.model.setShowsFilesPanel(true)

    #expect(harness.model.pendingTextSearches[main.id] == nil)
    #expect(harness.model.staleTextSearches.contains(main.id))
  }

  @Test func aSearchGoneStaleUnderACoveredWindowRunsOnceItShowsWithTheAppInFront() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    harness.platform.isWorkspaceWindowVisible = false
    try harness.write("marker\n", to: "b.txt", in: main)
    await harness.model.noteTextSearchChanges(
      harness.model.fileChangeTargets([main.folder.appending(path: "b.txt")])
    )

    harness.platform.isWorkspaceWindowVisible = true
    harness.platform.onWorkspaceWindowDidBecomeVisible?()

    try await waitUntil {
      harness.model.textSearchState(of: main.id).results?.files.map(\.path) == ["a.txt", "b.txt"]
    }
    #expect(harness.model.textSearchState(of: main.id).results?.files.count == 2)
  }

  @Test func aChangeGitIgnoresWhileThePageIsAwayLeavesTheSearchCurrent() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("built/\n", to: ".gitignore", in: main)
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    harness.model.setShowsFilesPanel(false)
    try harness.write("marker\n", to: "built/out.txt", in: main)

    await harness.model.noteTextSearchChanges(
      harness.model.fileChangeTargets([main.folder.appending(path: "built/out.txt")])
    )

    #expect(!harness.model.staleTextSearches.contains(main.id))
  }

  @Test func aFileChangedDuringTheFirstSearchMarksItStale() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    harness.model.setTextSearchQuery(TextSearchQuery(text: "marker"), in: main.id)
    harness.model.setShowsFilesPanel(false)
    try harness.write("marker\n", to: "b.txt", in: main)

    await harness.model.noteTextSearchChanges(
      harness.model.fileChangeTargets([main.folder.appending(path: "b.txt")])
    )
    try await waitUntil { !harness.model.textSearchState(of: main.id).isSearching }

    #expect(harness.model.staleTextSearches.contains(main.id))
  }

  @Test func aFileNoLongerIgnoredIsSearchedWithTheAppBehind() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    harness.platform.isActive = false
    try harness.write("built/\n", to: ".gitignore", in: main)
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    try harness.write("x\n", to: "built/x.txt", in: main)
    await harness.model.noteFileChanges([main.folder.appending(path: "built/x.txt")])
    try harness.write("\n", to: ".gitignore", in: main)
    await harness.model.noteFileChanges([main.folder.appending(path: ".gitignore")])
    try await waitUntil { harness.model.pendingTextSearches[main.id] == nil }

    try harness.write("marker\n", to: "built/out.txt", in: main)
    await harness.model.noteFileChanges([main.folder.appending(path: "built/out.txt")])

    try await waitUntil {
      harness.model.textSearchState(of: main.id).results?.files.map(\.path)
        == ["a.txt", "built/out.txt"]
    }
    #expect(harness.model.textSearchState(of: main.id).results?.files.count == 2)
  }

  @Test func aSearchAlreadyStaleAsksGitNothingMoreWhileAway() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    harness.model.setShowsFilesPanel(false)
    harness.model.staleTextSearches.insert(main.id)
    try harness.write("x\n", to: "built/out.txt", in: main)

    await harness.model.noteTextSearchChanges(
      harness.model.fileChangeTargets([main.folder.appending(path: "built/out.txt")])
    )

    #expect(harness.model.ignoreVerdicts[main.id] == nil)
  }

  @Test func aRerunAskedForMidSearchIsLeftStaleOnceThePageHasGone() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let gate = harness.root.appending(path: "grep-gate")
    let (model, main) = try harness.modelOnHeldSearch(until: gate, laterUntil: gate)
    model.setTextSearchQuery(TextSearchQuery(text: "marker"), in: main.id)
    try await waitUntil { model.textSearchState(of: main.id).results != nil }
    try #require(model.textSearchState(of: main.id).results != nil)
    model.rerunTextSearch(of: main.id)
    model.setShowsFilesPanel(false)

    try Data().write(to: gate)
    try await waitUntil { !model.textSearchState(of: main.id).isSearching }

    #expect(model.pendingTextSearches[main.id] == nil)
    #expect(model.staleTextSearches.contains(main.id))
  }

  @Test func aForgottenWorktreesSearchIsNeverMarkedStale() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    harness.model.setShowsFilesPanel(false)
    harness.model.removeProject(harness.project)

    harness.model.rerunTextSearchOrMarkItStale(of: main.id)

    #expect(!harness.model.staleTextSearches.contains(main.id))
  }

  @Test func aChangeToGitsOwnFilesAloneSearchesNothingAgain() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)

    await harness.model.noteTextSearchChanges(
      harness.model.fileChangeTargets([main.folder.appending(path: ".git/index")])
    )

    #expect(harness.model.pendingTextSearches[main.id] == nil)
  }

  @Test func aChangeInsideANestedRepositorysGitFilesSearchesNothingAgain() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try harness.write("x\n", to: "vendor/x/.git/index", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)

    await harness.model.noteTextSearchChanges(
      harness.model.fileChangeTargets([main.folder.appending(path: "vendor/x/.git/index")])
    )

    #expect(harness.model.pendingTextSearches[main.id] == nil)
  }
}
