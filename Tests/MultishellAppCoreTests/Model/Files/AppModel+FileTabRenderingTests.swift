import Foundation
import MultishellCore
import MultishellGitKit
import TestScratch
import Testing

@testable import MultishellAppCore

@Suite(.serialized) @MainActor
struct AppModelFileTabRenderingTests {
  private func changeReadme(_ harness: GitHarness, in main: Worktree, of tab: FileTab) async throws
  {
    try "# Title\nchanged\n".write(
      to: main.path.appending(path: "README.md"),
      atomically: true,
      encoding: .utf8,
    )
    harness.model.noteFileTabChanged(tab.id)
    try await waitUntil { harness.model.changeKind(of: tab) == .modified }
  }

  @Test func aMarkdownTabOffersTheSwitchAndStartsOnSourceWhileATextTabOffersNone() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    try "plain\n".write(
      to: main.path.appending(path: "notes.txt"),
      atomically: true,
      encoding: .utf8,
    )
    let (readme, _) = try harness.openFileTab()
    _ = try await harness.rowsArrive(in: readme.id)

    #expect(harness.model.offersRenderingSwitch(for: readme))
    #expect(harness.model.rendering(of: readme) == .source)
    harness.model.setFileTabRendering(.rendered)
    #expect(harness.model.renderedKind(of: readme) == .markdown)

    let (notes, _) = try harness.openFileTab("notes.txt")
    _ = try await harness.rowsArrive(in: notes.id)

    #expect(!harness.model.offersRenderingSwitch(for: notes))
    #expect(harness.model.rendering(of: notes) == .source)
    #expect(harness.model.renderedKind(of: notes) == nil)
    #expect(harness.model.renderedKind(of: readme) == nil, "hidden, its rows let go")
  }

  @Test func aMarkdownFileGoneBeforeItWasOpenedHasNothingToRenderAndStaysOnSource() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let main = try #require(harness.worktree(onBranch: "main"))
    try FileManager.default.removeItem(at: main.path.appending(path: "README.md"))
    harness.model.setFileTabRendering(.rendered)

    let (readme, _) = try harness.openFileTab()
    _ = try await harness.rowsArrive(in: readme.id)

    #expect(!harness.model.offersRenderingSwitch(for: readme))
    #expect(harness.model.renderedKind(of: readme) == nil)
  }

  @Test func findOnARenderedPageDoesNotTakeTheTextSelectedInSource() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (tab, _) = try harness.openFileTab()
    _ = try await harness.rowsArrive(in: tab.id)
    harness.model.noteFileTabSelection("Title", of: tab.id)

    harness.model.setFileTabRendering(.rendered)
    harness.model.showFind()

    #expect(harness.model.findBarTargetIDs.contains(tab.id))
    #expect(harness.model.findText(of: tab.id).isEmpty)
  }

  @Test func aSwitchLeavesTheFindAndSelectionOfAMarkdownTabItCannotRender() throws {
    let harness = Harness()
    let tab = try #require(harness.store.openFileTab(path: "gone.md", in: harness.main.id))
    let removed = FileTabRows(
      lines: (1...3).map { DiffLine(kind: .removed, oldNumber: $0, newNumber: nil, text: "a") },
      marksStaging: true,
    )
    harness.model.fileTabReadings[tab.id] = FileTabReading(
      content: .text(removed),
      isFileGone: true,
    )
    harness.model.openFind(on: "a", in: tab.id)
    harness.model.stepFileFind(.next, in: tab.id)
    harness.model.noteFileTabSelection("a", of: tab.id)

    harness.model.setFileTabRendering(.rendered)

    #expect(harness.model.selectedFileFindMatch(of: tab.id) == 1)
    #expect(harness.model.fileTabSelections[tab.id] == "a")
  }

  @Test func aSwitchDropsTheSelectionOfAHiddenMarkdownTabThatWillDrawItsPage() throws {
    let harness = Harness()
    let tab = try #require(harness.store.openFileTab(path: "README.md", in: harness.main.id))
    harness.model.fileTabReadings[tab.id] = FileTabReading(
      content: .released(changeKind: nil),
      isFileGone: false,
    )
    harness.model.noteFileTabSelection("Title", of: tab.id)

    harness.model.setFileTabRendering(.rendered)

    #expect(harness.model.fileTabSelections[tab.id] == nil)
  }

  @Test func aSwitchKeepsTheSelectionOfAHiddenMarkdownTabWhoseFileWentWhileItWasLetGo() throws {
    let harness = Harness()
    let tab = try #require(harness.store.openFileTab(path: "README.md", in: harness.main.id))
    harness.model.fileTabReadings[tab.id] = FileTabReading(
      content: .released(changeKind: nil),
      isFileGone: true,
    )
    harness.model.noteFileTabSelection("Title", of: tab.id)

    harness.model.setFileTabRendering(.rendered)

    #expect(harness.model.fileTabSelections[tab.id] == "Title")
  }

  @Test func aRenderedTabShowsNoSplitAndNoStepsAndIgnoresAStep() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (tab, main) = try harness.openFileTab()
    try await changeReadme(harness, in: main, of: tab)
    harness.model.setFileTabLayout(.split)
    harness.model.noteChangeSteps(ChangeSteps(hasNext: true, hasPrevious: false), of: tab.id)
    #expect(harness.model.shownSplit(of: tab) != nil)

    harness.model.setFileTabRendering(.rendered)
    harness.model.stepToChange(.next, in: tab.id)

    #expect(harness.model.shownSplit(of: tab) == nil)
    #expect(harness.model.layout(of: tab) == .split, "the greyed switch still shows the choice")
    #expect(harness.model.isRendered(tab))
    #expect(harness.model.changeSteps(of: tab.id) == .neitherWay)
    harness.model.setFileTabRendering(.source)
    #expect(harness.model.takeChangeStepRequests(tab.id).isEmpty)
    #expect(!harness.model.isRendered(tab))
  }

  @Test func findInARenderedTabWaitsForThePageAndCountsItsText() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (tab, main) = try harness.openFileTab()
    try await changeReadme(harness, in: main, of: tab)
    harness.model.setFileTabRendering(.rendered)
    harness.model.showFind()
    harness.model.setFindText("title", of: tab.id)
    #expect(harness.model.fileFindMatches(of: tab.id).isEmpty)

    harness.model.noteRenderedText("Title\nchanged and titled", of: tab.id)

    #expect(harness.model.fileFindMatches(of: tab.id) == [0..<5, 18..<23])
    #expect(harness.model.selectedFileFindMatch(of: tab.id) == 0)
  }

  @Test func aPageShownAgainIsSearchedOnlyOnceItReportsItsTextAfresh() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (tab, main) = try harness.openFileTab()
    try await changeReadme(harness, in: main, of: tab)
    harness.model.setFileTabRendering(.rendered)
    harness.model.noteRenderedText("stale stale", of: tab.id)
    harness.model.showFind()
    harness.model.setFindText("stale", of: tab.id)
    #expect(harness.model.fileFindMatches(of: tab.id).count == 2)

    harness.model.setFileTabRendering(.source)
    harness.model.setFileTabRendering(.rendered)
    #expect(harness.model.fileFindMatches(of: tab.id).isEmpty)
    harness.model.noteRenderedText("stale stale", of: tab.id)

    #expect(harness.model.fileFindMatches(of: tab.id).count == 2)
  }

  @Test func aSwitchBackToSourceSearchesTheRowsAfresh() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let (tab, main) = try harness.openFileTab()
    try await changeReadme(harness, in: main, of: tab)
    harness.model.setFileTabRendering(.rendered)
    harness.model.noteRenderedText("changed changed changed", of: tab.id)
    harness.model.showFind()
    harness.model.setFindText("changed", of: tab.id)
    harness.model.findNext(in: tab.id)
    harness.model.findNext(in: tab.id)
    #expect(harness.model.selectedFileFindMatch(of: tab.id) == 2)

    harness.model.setFileTabRendering(.source)

    #expect(harness.model.fileFindMatches(of: tab.id).count == 1)
    #expect(harness.model.selectedFileFindMatch(of: tab.id) == 0)
  }
}
