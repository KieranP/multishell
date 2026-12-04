import Foundation
import MultishellCore
import TestScratch
import Testing

@testable import MultishellAppCore

@Suite(.serialized) @MainActor
struct AppModelTextSearchRowsTests {
  @Test func downWalksTheLinesSkippingACollapsedFile() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\nmarker\n", to: "a.txt", in: main)
    try harness.write("marker\n", to: "b.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    harness.model.toggleTextSearchFile("a.txt", in: main.id)

    harness.model.stepTextSearchSelection(.next, in: main.id)
    harness.model.stepTextSearchSelection(.next, in: main.id)

    #expect(
      harness.model.textSearchState(of: main.id).selectedHit
        == TextSearchHitID(path: "b.txt", line: 1)
    )
    #expect(
      harness.model.textSearchRows(of: main.id).map(\.id) == [
        .file("a.txt"), .file("b.txt"), .hit(TextSearchHitID(path: "b.txt", line: 1)),
      ]
    )
  }

  @Test func returnAfterANewQueryOpensItsFirstLineNotTheOneSelectedBefore() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("foo bar\nfoo bar\n", to: "a.txt", in: main)
    try harness.write("foo bar\n", to: "z.txt", in: main)
    try await harness.search(TextSearchQuery(text: "foo"), in: main)
    harness.model.updateTextSearch(of: main.id) { state in
      state.selectedHit = TextSearchHitID(path: "a.txt", line: 2)
    }
    try await harness.search(TextSearchQuery(text: "foo b"), in: main)

    await harness.model.openSelectedTextSearchHit(in: main.id)

    #expect(
      harness.model.textSearchState(of: main.id).selectedHit
        == TextSearchHitID(path: "a.txt", line: 1)
    )
  }

  @Test func downAfterCollapsingTheSelectedLinesFileTakesTheNextLineShown() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\nmarker\n", to: "a.txt", in: main)
    try harness.write("marker\n", to: "b.txt", in: main)
    try harness.write("marker\n", to: "c.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    harness.model.updateTextSearch(of: main.id) { state in
      state.selectedHit = TextSearchHitID(path: "b.txt", line: 1)
    }
    harness.model.toggleTextSearchFile("b.txt", in: main.id)

    harness.model.stepTextSearchSelection(.next, in: main.id)

    #expect(
      harness.model.textSearchState(of: main.id).selectedHit
        == TextSearchHitID(path: "c.txt", line: 1)
    )
  }

  @Test func upAfterCollapsingTheSelectedLinesFileTakesTheLineShownBeforeIt() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\nmarker\n", to: "a.txt", in: main)
    try harness.write("marker\n", to: "b.txt", in: main)
    try harness.write("marker\n", to: "c.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    harness.model.updateTextSearch(of: main.id) { state in
      state.selectedHit = TextSearchHitID(path: "b.txt", line: 1)
    }
    harness.model.toggleTextSearchFile("b.txt", in: main.id)

    harness.model.stepTextSearchSelection(.previous, in: main.id)

    #expect(
      harness.model.textSearchState(of: main.id).selectedHit
        == TextSearchHitID(path: "a.txt", line: 2)
    )
  }

  @Test func returnAfterCollapsingTheSelectedLinesFileOpensThatLine() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try harness.write("marker\n", to: "b.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    harness.model.updateTextSearch(of: main.id) { state in
      state.selectedHit = TextSearchHitID(path: "b.txt", line: 1)
    }
    harness.model.toggleTextSearchFile("b.txt", in: main.id)

    await harness.model.openSelectedTextSearchHit(in: main.id)

    #expect(harness.model.workspace.fileTabs.map(\.path) == ["b.txt"])
  }

  @Test func upWithNothingSelectedTakesTheLastLine() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\nmarker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)

    harness.model.stepTextSearchSelection(.previous, in: main.id)

    #expect(
      harness.model.textSearchState(of: main.id).selectedHit
        == TextSearchHitID(path: "a.txt", line: 2)
    )
  }

  @Test func openingAHitSelectsItsMatchInTheFilesFind() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("Marker\nhay\nsome MARKER here\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)

    await harness.model.openTextSearchHit(
      TextSearchHitID(path: "a.txt", line: 3),
      in: main.id,
    )

    let tab = try #require(harness.model.workspace.fileTabs.first { $0.path == "a.txt" })
    try await waitUntil { harness.model.fileFindMatches(of: tab.id).count == 2 }
    #expect(harness.model.findText(of: tab.id) == "MARKER")
    #expect(harness.model.selectedFileFindMatch(of: tab.id) == 1)
  }

  @Test func aHitInARenderedMarkdownTabFindsItsTextOnThePage() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("# Marker\n\nhay\n\nmarker again\n", to: "a.md", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    harness.model.setFileTabRendering(.rendered)

    await harness.model.openTextSearchHit(TextSearchHitID(path: "a.md", line: 5), in: main.id)
    let tab = try #require(harness.model.workspace.fileTabs.first { $0.path == "a.md" })
    try await waitUntil { harness.model.isRendered(tab) }
    harness.model.noteRenderedText("Marker\nhay\nmarker again", of: tab.id)

    try await waitUntil { harness.model.fileFindMatches(of: tab.id).count == 2 }
    #expect(harness.model.findText(of: tab.id) == "marker")
    #expect(harness.model.selectedFileFindMatch(of: tab.id) == 0)
    #expect(harness.model.fileFindMatchRequests[tab.id] == nil)
  }

  @Test func aHitOpeningAnUnreadTabMovesTheSelectionOnceItsRowsCome() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\nmarker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)

    await harness.model.openTextSearchHit(
      TextSearchHitID(path: "a.txt", line: 2),
      in: main.id,
    )

    let tab = try #require(harness.model.workspace.fileTabs.first { $0.path == "a.txt" })
    try await waitUntil { harness.model.selectedFileFindMatch(of: tab.id) == 1 }
    #expect(harness.model.fileFindSelectionMoves(of: tab.id) > 0)
  }

  @Test func findTextTypedBeforeAHitsTabIsReadSelectsItsOwnFirstMatch() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("hay marker\nhay marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)

    await harness.model.openTextSearchHit(
      TextSearchHitID(path: "a.txt", line: 2),
      in: main.id,
    )
    let tab = try #require(harness.model.workspace.fileTabs.first { $0.path == "a.txt" })
    harness.model.setFindText("hay", of: tab.id)

    try await waitUntil { harness.model.fileFindMatches(of: tab.id).count == 2 }
    #expect(harness.model.fileFindMatches(of: tab.id).count == 2)
    #expect(harness.model.selectedFileFindMatch(of: tab.id) == 0)
  }

  @Test func openingAWholeWordHitSelectsTheOccurrenceGitMatched() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("foobar = foo\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "foo", matchesWholeWord: true), in: main)

    await harness.model.openTextSearchHit(
      TextSearchHitID(path: "a.txt", line: 1),
      in: main.id,
    )

    let tab = try #require(harness.model.workspace.fileTabs.first { $0.path == "a.txt" })
    try await waitUntil { harness.model.fileFindMatches(of: tab.id).count == 2 }
    #expect(harness.model.selectedFileFindMatch(of: tab.id) == 1)
  }

  @Test func openingAWholeWordHitOnTheFirstLineAfterAByteOrderMarkSelectsTheOneGitMatched()
    async throws
  {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("\u{FEFF}foobar = foo\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "foo", matchesWholeWord: true), in: main)

    await harness.model.openTextSearchHit(
      TextSearchHitID(path: "a.txt", line: 1),
      in: main.id,
    )

    let tab = try #require(harness.model.workspace.fileTabs.first { $0.path == "a.txt" })
    try await waitUntil { harness.model.fileFindMatches(of: tab.id).count == 2 }
    #expect(harness.model.fileFindMatches(of: tab.id).count == 2)
    #expect(harness.model.selectedFileFindMatch(of: tab.id) == 1)
  }

  @Test func returnBeforeANewQuerysSearchEndsOpensItsFirstHit() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("fo\n", to: "a.txt", in: main)
    try harness.write("foo\n", to: "b.txt", in: main)
    try await harness.search(TextSearchQuery(text: "fo"), in: main)

    harness.model.setTextSearchQuery(TextSearchQuery(text: "foo"), in: main.id)
    await harness.model.openSelectedTextSearchHit(in: main.id)

    #expect(harness.model.workspace.fileTabs.map(\.path) == ["b.txt"])
  }

  @Test func returnWithNothingSelectedOpensTheFirstLine() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try harness.write("marker\n", to: "b.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)

    await harness.model.openSelectedTextSearchHit(in: main.id)

    #expect(harness.model.workspace.fileTabs.map(\.path) == ["a.txt"])
    #expect(
      harness.model.textSearchState(of: main.id).selectedHit
        == TextSearchHitID(path: "a.txt", line: 1)
    )
  }

  @Test func returnOpensTheNewQuerysFirstFileWhileGitStillSearches() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let gate = harness.root.appendingPathComponent("grep-gate")
    let (model, main) = try harness.modelOnHeldSearch(until: gate, laterUntil: gate)
    try harness.write("marker\n", to: "a.txt", in: main)
    model.setTextSearchQuery(TextSearchQuery(text: "marker"), in: main.id)

    let opening = Task { await model.openSelectedTextSearchHit(in: main.id) }
    try await waitUntil { model.textSearchState(of: main.id).selectedHit != nil }

    #expect(
      model.textSearchState(of: main.id).selectedHit == TextSearchHitID(path: "a.txt", line: 1)
    )
    #expect(model.pendingTextSearches[main.id] != nil)
    FileManager.default.createFile(atPath: gate.path, contents: nil)
    await opening.value
  }

  @Test func aHitOpenedWhileItsTabWaitsOnARereadSelectsItsLineOnceTheReadLands() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("hay\nmarker\n", to: "a.txt", in: main)
    await harness.model.openFileAsTab("a.txt", in: main.id)
    let tab = try #require(harness.model.workspace.fileTabs.first { $0.path == "a.txt" })
    try await waitUntil { harness.model.fileTabReadings[tab.id] != nil }
    try harness.write("marker\nhay\nhay\nhay\nmarker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    harness.model.pendingFileTabReads[tab.id] = Task {}

    await harness.model.openTextSearchHit(TextSearchHitID(path: "a.txt", line: 5), in: main.id)
    harness.model.pendingFileTabReads[tab.id] = nil
    await harness.model.readFileTab(tab.id)

    try await waitUntil { harness.model.fileFindMatches(of: tab.id).count == 2 }
    #expect(harness.model.selectedFileFindMatch(of: tab.id) == 1)
  }

  @Test func aStepTakenBeforeTheHitsTabIsRereadIsNotUndoneByTheRead() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("hay\nmarker\n", to: "a.txt", in: main)
    await harness.model.openFileAsTab("a.txt", in: main.id)
    let tab = try #require(harness.model.workspace.fileTabs.first { $0.path == "a.txt" })
    try await waitUntil { harness.model.fileTabReadings[tab.id] != nil }
    try harness.write("marker\nhay\nmarker\nhay\nmarker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)
    harness.model.pendingFileTabReads[tab.id] = Task {}
    await harness.model.openTextSearchHit(TextSearchHitID(path: "a.txt", line: 5), in: main.id)

    harness.model.findNext(in: tab.id)
    harness.model.pendingFileTabReads[tab.id] = nil
    await harness.model.readFileTab(tab.id)

    try await waitUntil { harness.model.fileFindMatches(of: tab.id).count == 3 }
    #expect(harness.model.selectedFileFindMatch(of: tab.id) != 2)
  }

  @Test func openingAHitKeepsNoFileListingThePanelDoesNotShow() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("marker\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "marker"), in: main)

    await harness.model.openTextSearchHit(TextSearchHitID(path: "a.txt", line: 1), in: main.id)

    #expect(harness.model.fileTreeCache[main.id] == nil)
  }

  @Test func openingAHitWhoseLineHasSinceShortenedSelectsAMatchOnThatLine() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try harness.showSearchPage()
    try harness.write("12345678901foo\n", to: "a.txt", in: main)
    try await harness.search(TextSearchQuery(text: "foo"), in: main)
    try harness.write("foo\n1234567foo\n", to: "a.txt", in: main)

    await harness.model.openTextSearchHit(TextSearchHitID(path: "a.txt", line: 1), in: main.id)

    let tab = try #require(harness.model.workspace.fileTabs.first { $0.path == "a.txt" })
    try await waitUntil { harness.model.fileFindMatches(of: tab.id).count == 2 }
    #expect(harness.model.selectedFileFindMatch(of: tab.id) == 0)
  }
}
