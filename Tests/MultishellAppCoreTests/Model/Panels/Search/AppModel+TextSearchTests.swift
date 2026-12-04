import Foundation
import MultishellCore
import MultishellGitKit
import TestScratch
import Testing

@testable import MultishellAppCore

@Suite(.serialized) @MainActor
struct AppModelTextSearchTests {
  @Test func aQueryListsEachMatchingFileInPathOrderOverItsLines() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\nhay\nmarker again\n", to: "src/b.txt", in: main)
    try harness.write("a marker\n", to: "a.txt", in: main)

    try await harness.search(TextSearchQuery(text: "marker"), in: main)

    #expect(
      harness.model.textSearchRows(of: main.id).map(\.id) == [
        .file("a.txt"), .hit(TextSearchHitID(path: "a.txt", line: 1)),
        .file("src/b.txt"), .hit(TextSearchHitID(path: "src/b.txt", line: 1)),
        .hit(TextSearchHitID(path: "src/b.txt", line: 3)),
      ]
    )
    let summary = t(
      "text-search.summary",
      t("text-search.match-count", 3),
      t("text-search.file-count", 2),
    )
    #expect(harness.model.textSearchFooter(of: main.id) == summary)
  }

  @Test func aRerunAskedWhileTheNextKeyIsAwaitedSearchesOnce() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let model = try harness.modelOnFakeGit(
      """
      case "$*" in
        *grep*) printf '%s\\000%s\\000%s\\n' a.txt 1 foo ;;
      esac
      exit 0
      """,
      platform: harness.platform,
    )
    let main = try harness.showSearchPage(on: model)
    model.setTextSearchQuery(TextSearchQuery(text: "fo"), in: main.id)

    model.rerunTextSearch(of: main.id)

    try await waitUntil {
      model.pendingTextSearches[main.id] == nil && model.textSearchState(of: main.id).results != nil
    }
    #expect(harness.gitCalls().filter { $0.contains("grep --untracked") }.count == 1)
  }

  @Test func forgettingAWorktreeWithNoFieldRequestRedrawsNoField() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    let wrote = AtomicFlag()
    withObservationTracking {
      _ = harness.model.textSearchFieldRequests
    } onChange: {
      wrote.raise()
    }

    harness.model.forgetTextSearches(of: [main.id])

    #expect(!wrote.isRaised)
  }

  @Test func aQueryWithNoGitSaysGitIsMissingNotNoMatches() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    harness.model.coordinator = nil

    harness.model.setTextSearchQuery(TextSearchQuery(text: "marker"), in: main.id)

    #expect(
      harness.model.textSearchState(of: main.id).results?.failure
        == t("error.git-not-found-message")
    )
    #expect(harness.model.textSearchEmptyText(of: main.id) == nil)
  }

  @Test func clearingTheFieldClearsTheResults() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)

    try await harness.search(TextSearchQuery(), in: main)

    #expect(harness.model.textSearchState(of: main.id).results == nil)
    #expect(harness.model.textSearchRows(of: main.id).isEmpty)
  }

  @Test func aForgottenWorktreeTakesItsSearchWithIt() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)

    harness.model.forgetWorktrees([main.id])

    #expect(harness.model.textSearchStates[main.id] == nil)
  }

  @Test func aQueryTypedIntoARemovedWorktreesFieldKeepsNoState() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    harness.model.removeProject(harness.project)
    try #require(harness.model.workspace.worktree(main.id) == nil)

    harness.model.setTextSearchQuery(TextSearchQuery(text: "marker"), in: main.id)

    #expect(harness.model.textSearchStates[main.id] == nil)
  }

  @Test func aQueryChangedAndBackBeforeTheNextKeyKeepsItsListUntilTheSearchEnds() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let gate = harness.root.appendingPathComponent("grep-gate")
    let laterGate = harness.root.appendingPathComponent("later-grep-gate")
    let (model, main) = try harness.modelOnHeldSearch(until: gate, laterUntil: laterGate)
    FileManager.default.createFile(atPath: gate.path, contents: nil)
    model.setTextSearchQuery(TextSearchQuery(text: "marker"), in: main.id)
    try await waitUntil { !model.textSearchState(of: main.id).isSearching }
    let shown = { model.textSearchState(of: main.id).results?.files.map(\.path) }

    model.setTextSearchQuery(TextSearchQuery(text: "marker", matchesCase: true), in: main.id)
    model.setTextSearchQuery(TextSearchQuery(text: "marker"), in: main.id)
    let laterListed = harness.root.appendingPathComponent("later-listed")
    try await waitUntil { FileManager.default.fileExists(atPath: laterListed.path) }
    try #require(FileManager.default.fileExists(atPath: laterListed.path))
    try await waitUntil({ shown() != ["a.txt", "b.txt"] }, seconds: 1)

    #expect(shown() == ["a.txt", "b.txt"])
    FileManager.default.createFile(atPath: laterGate.path, contents: nil)
    try await waitUntil { !model.textSearchState(of: main.id).isSearching }
    #expect(shown() == ["c.txt", "d.txt"])
  }

  @Test func aNewQuerysResultsShowEveryFileTheLastOnesCollapsed() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    harness.model.toggleTextSearchFile("a.txt", in: main.id)

    harness.model.setTextSearchQuery(TextSearchQuery(text: "mark"), in: main.id)
    let whileSearching = harness.model.textSearchState(of: main.id).collapsedPaths
    try await waitUntil { !harness.model.textSearchState(of: main.id).isSearching }

    #expect(whileSearching == ["a.txt"], "the old list keeps its rows until the new one lands")
    #expect(harness.model.textSearchState(of: main.id).collapsedPaths.isEmpty)
  }
}
