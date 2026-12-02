import Foundation
import MultishellCore
import MultishellGitKit
import TestScratch
import Testing

@testable import MultishellAppCore

@Suite(.serialized) @MainActor
struct AppModelControlTextSearchTests {
  @MainActor private final class Replied {
    var files: [[String: Any]]?
  }

  @Test func aSearchIsAnsweredWithWhatGitFoundOnceItHas() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("x needle\n", to: "src/a.txt", in: main)

    let reply = await harness.model.answer(
      .searchFiles(TextSearchQuery(text: "needle", paths: "src/"))
    )

    let files = reply.outputFields["files"] as? [[String: Any]] ?? []
    #expect(files.map { $0["path"] as? String } == ["src/a.txt"])
    let lines = files.first?["lines"] as? [[String: Any]] ?? []
    #expect(lines.first?["text"] as? String == "x needle")
    #expect(reply.outputFields["matchCount"] as? Int == 1)
  }

  @Test func aSearchUnderACoveredWindowIsStillAnswered() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("x needle\n", to: "a.txt", in: main)
    harness.platform.isWorkspaceWindowVisible = false

    let reply = await harness.model.answer(.searchFiles(TextSearchQuery(text: "needle")))

    #expect(reply.outputFields["matchCount"] as? Int == 1)
  }

  @Test func aSearchWithNoGitIsRefusedAsSuch() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    _ = try harness.showSearchPage()
    harness.model.coordinator = nil

    let reply = await harness.model.answer(.searchFiles(TextSearchQuery(text: "needle")))

    #expect(reply == .refused(.gitNotFound))
  }

  @Test func aLineCutAroundItsMatchSaysSo() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write(
      String(repeating: "x", count: 1_200) + " needle\nneedle\n",
      to: "a.txt",
      in: main,
    )

    let reply = await harness.model.answer(.searchFiles(TextSearchQuery(text: "needle")))

    let files = reply.outputFields["files"] as? [[String: Any]] ?? []
    let lines = files.first?["lines"] as? [[String: Any]] ?? []
    #expect(lines.map { $0["isCut"] as? Bool } == [true, false])
  }

  @Test func theSameSearchAskedAgainWithThePageAwayFindsFilesWrittenSince() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    harness.model.setFilesPanelMode(.files)
    try harness.write("needle\n", to: "a.txt", in: main)
    _ = await harness.model.answer(.searchFiles(TextSearchQuery(text: "needle")))
    try harness.write("needle\n", to: "b.txt", in: main)

    let reply = await harness.model.answer(.searchFiles(TextSearchQuery(text: "needle")))

    let files = reply.outputFields["files"] as? [[String: Any]] ?? []
    #expect(files.map { $0["path"] as? String } == ["a.txt", "b.txt"])
  }

  @Test func aSearchWithNoWorktreeInViewIsRefused() async {
    let harness = Harness()

    let reply = await harness.messageSource.ask(.searchFiles(TextSearchQuery(text: "x")))

    #expect(reply == .refused(.nothingInView))
  }

  @Test func aReplyWaitsOnlyForTheSearchItAskedFor() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let gate = harness.root.appendingPathComponent("grep-gate")
    let laterGate = harness.root.appendingPathComponent("later-grep-gate")
    let (model, main) = try harness.modelOnHeldSearch(until: gate, laterUntil: laterGate)
    let replied = Replied()

    let asking = Task {
      let reply = await model.answer(.searchFiles(TextSearchQuery(text: "needle")))
      replied.files = reply.outputFields["files"] as? [[String: Any]]
    }
    try await waitUntil { model.pendingTextSearches[main.id] != nil }
    model.textSearchesAskedAgain.insert(main.id)
    FileManager.default.createFile(atPath: gate.path, contents: nil)
    try await waitUntil { replied.files != nil }

    #expect(replied.files?.map { $0["path"] as? String } == ["a.txt", "b.txt"])
    FileManager.default.createFile(atPath: laterGate.path, contents: nil)
    await asking.value
  }

  @Test func aSearchClearedBeforeGitAnswersIsRefusedNotAnsweredEmpty() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let gate = harness.root.appendingPathComponent("grep-gate")
    let (model, main) = try harness.modelOnHeldSearch(until: gate, laterUntil: gate)

    let asking = Task { await model.answer(.searchFiles(TextSearchQuery(text: "needle"))) }
    try await waitUntil { model.pendingTextSearches[main.id] != nil }
    model.setTextSearchQuery(TextSearchQuery(text: ""), in: main.id)

    #expect(await asking.value == .refused(.searchCancelled))
  }

  @Test func aRequestCancelledByTheHelperStopsWaitingAndLeavesThePagesSearchRunning() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let gate = harness.root.appendingPathComponent("grep-gate")
    let (model, main) = try harness.modelOnHeldSearch(until: gate, laterUntil: gate)
    let finished = AtomicFlag()
    let asking = Task {
      let reply = await model.answer(.searchFiles(TextSearchQuery(text: "needle")))
      finished.raise()
      return reply
    }
    try await waitUntil { model.pendingTextSearches[main.id] != nil }

    asking.cancel()
    try await waitUntil({ finished.raised }, seconds: 5)

    try #require(finished.raised)
    #expect(await asking.value == .refused(.searchCancelled))
    #expect(model.pendingTextSearches[main.id] != nil)
    FileManager.default.createFile(atPath: gate.path, contents: nil)
    try await waitUntil { model.pendingTextSearches[main.id] == nil }
  }

  @Test func askingForTheQueryShownKeepsItsListUntilTheNewSearchEnds() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let gate = harness.root.appendingPathComponent("grep-gate")
    let laterGate = harness.root.appendingPathComponent("later-grep-gate")
    let (model, main) = try harness.modelOnHeldSearch(until: gate, laterUntil: laterGate)
    FileManager.default.createFile(atPath: gate.path, contents: nil)
    model.setTextSearchQuery(TextSearchQuery(text: "needle"), in: main.id)
    try await waitUntil { !model.textSearchState(of: main.id).isSearching }
    let shown = { model.textSearchState(of: main.id).results?.files.map(\.path) }

    let asking = Task { await model.answer(.searchFiles(TextSearchQuery(text: "needle"))) }
    let laterListed = harness.root.appendingPathComponent("later-listed")
    try await waitUntil { FileManager.default.fileExists(atPath: laterListed.path) }
    try #require(FileManager.default.fileExists(atPath: laterListed.path))
    try await waitUntil({ shown() != ["a.txt", "b.txt"] }, seconds: 1)

    #expect(shown() == ["a.txt", "b.txt"])
    FileManager.default.createFile(atPath: laterGate.path, contents: nil)
    _ = await asking.value
    #expect(shown() == ["c.txt", "d.txt"])
  }
}
